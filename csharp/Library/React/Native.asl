module React.Native
{
    import { Tag, Element, Events, Screens, Components, AccessibilityActionInfo, AccessibilityState, AccessibilityValue, PressableStateCallbackType } from React;
    import { List } from System.Collections;
    import { Math } from System;
    import { Tailwind } from Tailwind;

    // The components, drawn with Frame's own controls: what a UI is written with.
    // `import { View, Text, Pressable } from React.Native;`
    //
    // They are the host's: `<Pressable>` is a call that makes a
    // tag (no hooks, nothing to reconcile but its props), and the control under it does the pressing,
    // the hover and pressed looks, the typing and the scrolling natively - the script hears only what
    // it asked to (`onPress`, `onChangeText`, `onValueChange`).
    //
    // Styles: `style={{ padding: 8, backgroundColor: "#223" }}` or a list of them,
    // later ones winning (`style={[styles.card, chosen ? styles.chosen : null]}`). `cls` names classes of
    // the stylesheet too (with :hover/:pressed), and `enter`/`exit`/`animate` move a view (see UI.md): `animate` with
    // `delay` (seconds) starts later, with `loop` goes again and again (from where it started, or there and back with
    // `reverse`: a spinning ray, a pulse), with `easing` ("linear", "ease", "easeIn", "easeOut", "easeInOut", "backOut").

    private touched: any = { opacity: 0.2 };

    // A style with Tailwind's classes under it (`style` wins)
    private function classed(style, className: string): any
    {
        if (className.length == 0) { return style; }
        const made = Tailwind.style(className);
        if (made == null) { return style; }
        return style == null ? made : [made, style];
    }

    // A state's style: the className's for it under the one given
    private function stated(given, fromClass): any
    {
        if (fromClass == null) { return given; }
        return given == null ? fromClass : [fromClass, given];
    }

    // A tag with what every view takes
    private function Box(type: string, key: string, cls: string, style, enter, exit, animate): Tag
    {
        const made = new Tag(type, key);
        if (cls.length > 0) { made.prop("cls", cls); }
        if (style != null) { made.prop("style", style); }
        if (enter != null) { made.prop("enter", enter); }
        if (exit != null) { made.prop("exit", exit); }
        if (animate != null) { made.prop("animate", animate); }
        return made;
    }

    /**
     * What a View takes: React Native's ViewProps (react-native 0.81), every one of them by its name and type, and
     * ASL's own after them (`cls`, `anchor`, `enter`/`exit`/`animate`, drags, the wheel, `onCancel`). Those the
     * host has nothing for (the responder system, TV, Android's and iOS's own) are taken and do nothing.
     */
    public type ViewProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /**
         * Tailwind classes: `"flex-1 items-center bg-slate-900 p-4"`, with `dark:`, `md:`, `landscape:`, `ios:`... (and
         * `hover:` `active:` `focus:` `disabled:` on what is pressed). `style` wins over them.
         */
        className?: string,
        /** What is inside it. */
        children?: any[],

        /** The accessibility actions it offers: `[{ name: "activate" }, { name: "increment", label: "More" }]`. */
        accessibilityActions?: AccessibilityActionInfo[],
        /** iOS: what is in it is hidden from a screen reader. */
        accessibilityElementsHidden?: bool,
        /** What happens when it is used, read after its label. */
        accessibilityHint?: string,
        /** iOS: its colours are kept when the screen's are inverted. */
        accessibilityIgnoresInvertColors?: bool,
        /** What a screen reader reads for it. */
        accessibilityLabel?: string,
        /** Android: the nativeID (or ids) of what labels it. */
        accessibilityLabelledBy?: any,
        /** iOS: the language its label is read in ("en-US"). */
        accessibilityLanguage?: string,
        /** iOS: the large content viewer's title. */
        accessibilityLargeContentTitle?: string,
        /** Android: how a change of it is told. */
        accessibilityLiveRegion?: "none" | "polite" | "assertive",
        /** iOS: whether it responds to the user. */
        accessibilityRespondsToUserInteraction?: bool,
        /** What it is to a screen reader: "button", "header", "link", "image"... */
        accessibilityRole?: string,
        /** iOS: shows the large content viewer when held. */
        accessibilityShowsLargeContentViewer?: bool,
        /** What it is now: `{ disabled: true, selected: false }`. */
        accessibilityState?: AccessibilityState,
        /** The value read out: `{ min: 0, max: 100, now: 40 }`. */
        accessibilityValue?: AccessibilityValue,
        /** iOS: a screen reader ignores what is beside it. */
        accessibilityViewIsModal?: bool,
        /** It is one element to a screen reader. */
        accessible?: bool,
        /** Busy, to a screen reader. */
        "aria-busy"?: bool,
        /** Checked (`"mixed"`: some), to a screen reader. */
        "aria-checked"?: any,
        /** Disabled, to a screen reader. */
        "aria-disabled"?: bool,
        /** Expanded, to a screen reader. */
        "aria-expanded"?: bool,
        /** Hidden from a screen reader. */
        "aria-hidden"?: bool,
        /** What a screen reader reads for it. */
        "aria-label"?: string,
        /** The nativeID of what labels it. */
        "aria-labelledby"?: string,
        /** How a change of it is told. */
        "aria-live"?: "polite" | "assertive" | "off",
        /** A screen reader ignores what is beside it. */
        "aria-modal"?: bool,
        /** Selected, to a screen reader. */
        "aria-selected"?: bool,
        /** The value's highest. */
        "aria-valuemax"?: double,
        /** The value's lowest. */
        "aria-valuemin"?: double,
        /** The value now. */
        "aria-valuenow"?: double,
        /** The value as it is read out. */
        "aria-valuetext"?: string,
        /** Android: may be left out of the native tree. */
        collapsable?: bool,
        /** Android: what is in it may be left out of the native tree. */
        collapsableChildren?: bool,
        /** Whether the focus reaches it. */
        focusable?: bool,
        /** TV: it has the focus first. */
        hasTVPreferredFocus?: bool,
        /** How far past its edges a touch still reaches it: `10`, or `{ top: 8, bottom: 8 }`. */
        hitSlop?: any,
        /** What a test or native code finds it by. */
        id?: string,
        /** Android: whether a screen reader reads it. */
        importantForAccessibility?: "auto" | "yes" | "no" | "no-hide-descendants",
        /** TV: whether it can be chosen. */
        isTVSelectable?: bool,
        /** What native code finds it by. */
        nativeID?: string,
        /** Android: drawn off screen to be faded as one. */
        needsOffscreenAlphaCompositing?: bool,
        /** An accessibility action it offers was used: `e.nativeEvent.actionName`. */
        onAccessibilityAction?: Events.AccessibilityActionHandler,
        /** iOS: the screen reader's escape. */
        onAccessibilityEscape?: Events.Handler,
        /** iOS: the screen reader's double tap. */
        onAccessibilityTap?: Events.Handler,
        /** It loses the focus. */
        onBlur?: Events.FocusHandler,
        /** It gets the focus. */
        onFocus?: Events.FocusHandler,
        /**
         * Told where layout put it, and again whenever that changes: `e.nativeEvent.layout` (`{ x, y, width, height }`,
         * in its parent). An `Events.HandlerOf` is told `{ layout, pageX, pageY }` as it is.
         */
        onLayout?: Events.LayoutHandler | Events.HandlerOf,
        /** iOS: the screen reader's two finger double tap. */
        onMagicTap?: Events.Handler,
        /** The responder system: whether it takes a moving touch. */
        onMoveShouldSetResponder?: Events.GestureQuestion,
        /** The responder system: whether it takes a moving touch, before what is in it is asked. */
        onMoveShouldSetResponderCapture?: Events.GestureQuestion,
        /** A pointer's press was cancelled. */
        onPointerCancel?: Events.PointerHandler,
        /** A pointer's press was cancelled (capture). */
        onPointerCancelCapture?: Events.PointerHandler,
        /** A pointer went down on it: `e.nativeEvent.offsetX`, `e.nativeEvent.button`. */
        onPointerDown?: Events.PointerHandler,
        /** A pointer went down on it (capture). */
        onPointerDownCapture?: Events.PointerHandler,
        /** A pointer came over it. */
        onPointerEnter?: Events.PointerHandler,
        /** A pointer came over it (capture). */
        onPointerEnterCapture?: Events.PointerHandler,
        /** A pointer left it. */
        onPointerLeave?: Events.PointerHandler,
        /** A pointer left it (capture). */
        onPointerLeaveCapture?: Events.PointerHandler,
        /** A pointer moved over it. */
        onPointerMove?: Events.PointerHandler,
        /** A pointer moved over it (capture). */
        onPointerMoveCapture?: Events.PointerHandler,
        /** A pointer came up on it. */
        onPointerUp?: Events.PointerHandler,
        /** A pointer came up on it (capture). */
        onPointerUpCapture?: Events.PointerHandler,
        /** The responder system: a touch it has ended. */
        onResponderEnd?: Events.GestureHandler,
        /** The responder system: it has the touch now. */
        onResponderGrant?: Events.GestureHandler,
        /** The responder system: its touch moved. */
        onResponderMove?: Events.GestureHandler,
        /** The responder system: another has the touch. */
        onResponderReject?: Events.GestureHandler,
        /** The responder system: its touch let go. */
        onResponderRelease?: Events.GestureHandler,
        /** The responder system: a touch of it started. */
        onResponderStart?: Events.GestureHandler,
        /** The responder system: its touch was taken from it. */
        onResponderTerminate?: Events.GestureHandler,
        /** The responder system: whether it lets another take its touch. */
        onResponderTerminationRequest?: Events.GestureQuestion,
        /** The responder system: whether it takes a touch that starts on it. */
        onStartShouldSetResponder?: Events.GestureQuestion,
        /** The responder system: whether it takes a touch that starts on it, before what is in it is asked. */
        onStartShouldSetResponderCapture?: Events.GestureQuestion,
        /** A touch on it was cancelled. */
        onTouchCancel?: Events.GestureHandler,
        /** A touch on it ended: `e.nativeEvent.locationX`. */
        onTouchEnd?: Events.GestureHandler,
        /** A touch on it ended (capture). */
        onTouchEndCapture?: Events.GestureHandler,
        /** A touch on it moved. */
        onTouchMove?: Events.GestureHandler,
        /** A touch started on it: `e.nativeEvent.locationX`, `e.nativeEvent.pageY`. */
        onTouchStart?: Events.GestureHandler,
        /**
         * Which of it the pointer reaches: "auto" (the default), "none" (neither it nor what is in it: clicks go
         * through), "box-none" (only what is in it), "box-only" (only it).
         */
        /** `pointer-events` is inherited, as in CSS: left out it is whatever it is in, and "auto" said under a
         *  frame that said "none" means it and hears again. */
        pointerEvents?: "box-none" | "none" | "box-only" | "auto" | "",
        /** What is out of a scroll view's sight is not drawn (Frame's lists do it themselves). */
        removeClippedSubviews?: bool,
        /** Android: drawn into a texture while it animates. */
        renderToHardwareTextureAndroid?: bool,
        /** What it is to a screen reader (the web's role): "button", "heading", "img"... */
        role?: string,
        /** Android: the screen reader's focus reaches it. */
        screenReaderFocusable?: bool,
        /** iOS: drawn once into a bitmap. */
        shouldRasterizeIOS?: bool,
        /** 0: the focus reaches it; -1: it does not. */
        tabIndex?: int,
        /** What a test finds it by. */
        testID?: string,
        /** TV: how much it grows under the focus. */
        tvParallaxMagnification?: double,
        /** TV: how far it shifts sideways under the focus. */
        tvParallaxShiftDistanceX?: double,
        /** TV: how far it shifts up and down under the focus. */
        tvParallaxShiftDistanceY?: double,
        /** TV: how far it tilts under the focus. */
        tvParallaxTiltAngle?: double,

        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /**
         * Moved every frame to a point the game names and sets (Frame's Anchors: a tag over a thing in the world),
         * from the top left of its parent (absolute, left and top 0), by its transform: following it lays nothing out.
         */
        anchor?: string,
        /** How it comes in when it appears: `{ from: { opacity: 0, translateY: 20 }, duration: 0.25 }` (see UI.md). */
        enter?,
        /** How it goes when it leaves: `{ to: { opacity: 0 }, duration: 0.2 }`; it stays until done. */
        exit?,
        /**
         * Moves it to these values, and again whenever they change: `{ to: { scale: 1.1 }, duration: 0.3, easing:
         * "easeOut" }`; `delay` (seconds), `loop`, `reverse`.
         */
        animate?,
        /** The pointer comes over it (as Pressable's): `e.nativeEvent.offsetX`. */
        onHoverIn?: Events.MouseHandler,
        /** The pointer leaves it. */
        onHoverOut?: Events.MouseHandler,
        /** A drag starts on it: `{ x, y, localX, localY, dx, dy, button }`. */
        onDragStart?: Events.HandlerOf,
        /** The pointer moves while dragging it: `{ x, y, localX, localY, dx, dy, button }`. */
        onDrag?: Events.HandlerOf,
        /** The drag ends. */
        onDragEnd?: Events.HandlerOf,
        /**
         * Which of its drags still scroll the scroll view it is in, as the web's touch-action, with `onDrag`: "pan-x"
         * (sideways ones scroll, the rest are its own: a card pulled up out of a row that scrolls sideways), "pan-y"
         * (up and down ones scroll), "none" (none scroll). Unset: every drag scrolls too.
         */
        touchAction?: string,
        /** The pointer moves over it: `{ x, y, localX, localY }`. */
        onMove?: Events.HandlerOf,
        /** The wheel turns over it: `{ wheel, wheelX, x, y }`, with `panned: true` for two fingers sliding (a trackpad, or two fingers on a touch screen) rather than a wheel or a pinch. */
        onWheel?: Events.HandlerOf,
        /** Backing out from inside it (Escape, a gamepad's B) that nothing in it took: a screen going back. */
        onCancel?: Events.Handler,
        /** Keeps the focus inside it while it holds it: a dialog's buttons, not the screen behind. */
        focusScope?: bool,
    };

    /**
     * The building block: a box laid out with flexbox (a column), React Native's View. Its pointer and touch events
     * (`onPointerDown`, `onTouchStart`...) and its gesture responder (`onStartShouldSetResponder`,
     * `onMoveShouldSetResponder`, `onResponderGrant`, `onResponderMove`, `onResponderRelease`, `onResponderTerminate`...,
     * or a PanResponder's `panHandlers`) are React Native's, with `e.nativeEvent`; `onDrag`, `onMove` and `onWheel` are
     * ASL's older ones and hear `{ x, y, localX, localY, dx, dy, wheel, button }`. `onCancel`: backing out from inside it (Escape, a
     * gamepad's B) that nothing in it took — a screen going back. `anchor`: moved every frame to a point the game names
     * and sets (Frame's Anchors: a tag over a thing in the world), from the top left of its parent (absolute, left and
     * top 0), by its transform: following it lays nothing out.
     *
     * @example
     * <View style={{ flexDirection: "row", gap: 8 }} onLayout={e => width.set(e.nativeEvent.layout.width)}><Text>Hi</Text></View>
     */
    public function View({
        key = "", style = null, className = "", children = null, focusable = false, onBlur = null, onFocus = null, onLayout = null,
        onPointerDown = null, onPointerEnter = null, onPointerLeave = null, onPointerMove = null, onPointerUp = null,
        onTouchEnd = null, onTouchMove = null, onTouchStart = null, pointerEvents = "",
        onStartShouldSetResponder = null, onStartShouldSetResponderCapture = null, onMoveShouldSetResponder = null,
        onMoveShouldSetResponderCapture = null, onResponderGrant = null, onResponderReject = null, onResponderStart = null,
        onResponderMove = null, onResponderEnd = null, onResponderRelease = null, onResponderTerminate = null,
        onResponderTerminationRequest = null,
        cls = "", anchor = "", enter = null, exit = null, animate = null, onHoverIn = null, onHoverOut = null,
        onDragStart = null, onDrag = null, onDragEnd = null, touchAction = "", onMove = null, onWheel = null, onCancel = null,
        focusScope = false,
    }: ViewProps): Tag
    {
        const made = Box("view", key, cls, classed(style, className), enter, exit, animate);
        if (pointerEvents.length > 0) { made.prop("pointerEvents", pointerEvents); }
        if (touchAction.length > 0) { made.prop("touchAction", touchAction); }
        if (anchor.length > 0) { made.prop("anchor", anchor); }
        if (focusScope) { made.prop("focusScope", true); }
        if (focusable) { made.prop("focusable", true); }
        if (onCancel != null) { made.prop("onCancel", onCancel); }
        if (onHoverIn != null) { made.prop("onHoverIn", onHoverIn); }
        if (onHoverOut != null) { made.prop("onHoverOut", onHoverOut); }
        if (onDragStart != null) { made.prop("onDragStart", onDragStart); }
        if (onDrag != null) { made.prop("onDrag", onDrag); }
        if (onDragEnd != null) { made.prop("onDragEnd", onDragEnd); }
        if (onMove != null) { made.prop("onMove", onMove); }
        if (onWheel != null) { made.prop("onWheel", onWheel); }
        if (onLayout != null) { made.prop("onLayout", onLayout); }
        if (onFocus != null) { made.prop("onFocus", onFocus); }
        if (onBlur != null) { made.prop("onBlur", onBlur); }
        if (onPointerDown != null) { made.prop("onPointerDown", onPointerDown); }
        if (onPointerEnter != null) { made.prop("onPointerEnter", onPointerEnter); }
        if (onPointerLeave != null) { made.prop("onPointerLeave", onPointerLeave); }
        if (onPointerMove != null) { made.prop("onPointerMove", onPointerMove); }
        if (onPointerUp != null) { made.prop("onPointerUp", onPointerUp); }
        if (onTouchStart != null) { made.prop("onTouchStart", onTouchStart); }
        if (onTouchMove != null) { made.prop("onTouchMove", onTouchMove); }
        if (onTouchEnd != null) { made.prop("onTouchEnd", onTouchEnd); }
        if (onStartShouldSetResponder != null) { made.prop("onStartShouldSetResponder", onStartShouldSetResponder); }
        if (onStartShouldSetResponderCapture != null) { made.prop("onStartShouldSetResponderCapture", onStartShouldSetResponderCapture); }
        if (onMoveShouldSetResponder != null) { made.prop("onMoveShouldSetResponder", onMoveShouldSetResponder); }
        if (onMoveShouldSetResponderCapture != null) { made.prop("onMoveShouldSetResponderCapture", onMoveShouldSetResponderCapture); }
        if (onResponderGrant != null) { made.prop("onResponderGrant", onResponderGrant); }
        if (onResponderReject != null) { made.prop("onResponderReject", onResponderReject); }
        if (onResponderStart != null) { made.prop("onResponderStart", onResponderStart); }
        if (onResponderMove != null) { made.prop("onResponderMove", onResponderMove); }
        if (onResponderEnd != null) { made.prop("onResponderEnd", onResponderEnd); }
        if (onResponderRelease != null) { made.prop("onResponderRelease", onResponderRelease); }
        if (onResponderTerminate != null) { made.prop("onResponderTerminate", onResponderTerminate); }
        if (onResponderTerminationRequest != null) { made.prop("onResponderTerminationRequest", onResponderTerminationRequest); }
        made.children = Element.kids(children);
        return made;
    }

    /** What a SafeAreaView takes. */
    public type SafeAreaViewProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /**
         * Tailwind classes: `"flex-1 items-center bg-slate-900 p-4"`, with `dark:`, `md:`, `landscape:`, `ios:`... (and
         * `hover:` `active:` `focus:` `disabled:` on what is pressed). `style` wins over them.
         */
        className?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /**
         * The edges it keeps clear: `["left", "right", "bottom"]`. By default left and right held sideways, top and
         * bottom upright.
         */
        edges?,
        /** What is inside it. */
        children?: any[],
    };

    /**
     * A View whose content keeps out of what a phone's notch, rounded corners and home bar cover (React.SafeArea):
     * padded by the safe area's insets on its `edges` — by default left and right held sideways (the home bar's bottom
     * left out: it fades in a game), top and bottom upright; or the ones listed, ["left", "right", "bottom"]. Following
     * the phone as it turns; nothing on a PC. A screen's background fills the screen, its content goes in one of these.
     */
    public function SafeAreaView({ key = "", style = null, className = "", cls = "", edges = null, children = null }: SafeAreaViewProps): Tag
    {
        const made = Box("view", key, cls, classed(style, className), null, null, null);
        made.prop("safeArea", true);
        if (edges != null) { made.prop("safeEdges", edges); }
        made.children = Element.kids(children);
        return made;
    }

    /** What a BlurView takes. */
    public type BlurViewProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /**
         * Tailwind classes: `"flex-1 items-center bg-slate-900 p-4"`, with `dark:`, `md:`, `landscape:`, `ios:`... (and
         * `hover:` `active:` `focus:` `disabled:` on what is pressed). `style` wins over them.
         */
        className?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /** How blurred, a radius in pixels (16 by default). */
        blur?: double,
        /** The colour over the blur, see-through: `"rgba(12, 12, 12, 0.55)"` by default. */
        tint?: string,
        /** What is inside it. */
        children?: any[],
    };

    /**
     * What is behind it (the world, the UI under it) seen blurred through it, tinted: a frosted panel. `blur` is the
     * radius in pixels, `tint` the colour over it (see-through); otherwise a View, its own style over both. It sees all
     * drawn before it, other BlurViews too (as on the web): its own area is copied and blurred, nothing on the low
     * preset.
     */
    public function BlurView({
        key = "", style = null, className = "", cls = "", blur = 16.0, tint = "rgba(12, 12, 12, 0.55)", children = null,
    }: BlurViewProps): Tag
    {
        const made = Box("view", key, cls, classed(style, className), null, null, null);
        made.prop("blur", blur).prop("tint", tint);
        made.children = Element.kids(children);
        return made;
    }

    /** What a Text takes: React Native's TextProps (a View's, and its text props), and ASL's own. */
    public type TextProps = ViewProps & {
        /** Greyed out, and pressing it does nothing. */
        disabled?: bool,
        /** At most this many lines, the last cut with an ellipsis (0: as many as it needs). */
        numberOfLines?: int,
        /** Held long (and then no `onPress`). */
        onLongPress?: Events.GestureHandler,
        /** Pressed: a tap or a click on it. */
        onPress?: Events.GestureHandler,
        /** A press starts on it. */
        onPressIn?: Events.GestureHandler,
        /** The press lets go. */
        onPressOut?: Events.GestureHandler,
        /** Specifies whether font should be scaled down automatically to fit given style constraints. */
        adjustsFontSizeToFit?: bool,
        /** Specifies whether fonts should scale to respect Text Size accessibility settings. */
        allowFontScaling?: bool,
        /** Hyphenation strategy */
        android_hyphenationFrequency?: "none" | "normal" | "full",
        /** Determines the types of data converted to clickable URLs in the text element. */
        dataDetectorType?: "none" | "link" | "phoneNumber" | "email" | "all",
        /** The Dynamic Type scale ramp to apply to this element on iOS. */
        dynamicTypeRamp?: "caption2" | "caption1" | "footnote" | "subheadline" | "callout" | "body" | "headline"
            | "title3" | "title2" | "title1" | "largeTitle",
        /**
         * This can be one of the following values: - `head` - The line is displayed so that the end fits in the
         * container and the missing text at the beginning of the line is indicated by an ellipsis glyph.
         */
        ellipsizeMode?: "head" | "middle" | "tail" | "clip",
        /** Line Break mode. */
        lineBreakMode?: "head" | "middle" | "tail" | "clip",
        /** Set line break strategy on iOS. */
        lineBreakStrategyIOS?: "none" | "standard" | "hangul-word" | "push-out",
        /** Specifies largest possible scale a font can reach when allowFontScaling is enabled. */
        maxFontSizeMultiplier?: double,
        /** Specifies smallest possible scale a font can reach when adjustsFontSizeToFit is enabled. */
        minimumFontScale?: double,
        /** Invoked on Text layout */
        onTextLayout?: Events.TextLayoutHandler,
        /** Defines how far your touch may move off of the button, before deactivating the button. */
        pressRetentionOffset?: any,
        /** Lets the user select text, to use the native copy and paste functionality. */
        selectable?: bool,
        /** The highlight color of the text. */
        selectionColor?: string,
        /** When `true`, no visual change is made when text is pressed down. */
        suppressHighlighting?: bool,
        /** Set text break strategy on Android API Level 23+ default is `highQuality`. */
        textBreakStrategy?: "simple" | "highQuality" | "balanced",
    };

    /**
     * Text: what is between its tags (`<Text>Day {day}</Text>`), or Texts inside it for runs styled
     * apart.
     *
     * @example
     * <Text style={{ fontSize: 18 }}>Day {day}</Text>
     */
    public function Text({
        key = "", style = null, className = "", cls = "", numberOfLines = 0, enter = null, exit = null, animate = null, children = null,
        disabled = false, onPress = null, onLongPress = null, onPressIn = null, onPressOut = null, onLayout = null,
    }: TextProps): Tag
    {
        const made = Box("text", key, cls, classed(style, className), enter, exit, animate);
        if (numberOfLines > 0) { made.prop("numberOfLines", numberOfLines); }
        if (disabled) { made.prop("disabled", true); }
        if (onPress != null) { made.prop("onPress", onPress); }
        if (onLongPress != null) { made.prop("onLongPress", onLongPress); }
        if (onPressIn != null) { made.prop("onPressIn", onPressIn); }
        if (onPressOut != null) { made.prop("onPressOut", onPressOut); }
        if (onLayout != null) { made.prop("onLayout", onLayout); }
        if (children == null) { return made.prop("value", ""); }

        let value = "";
        for (let i = 0; i < children.length; i++)
        {
            const part = children[i];
            if (part is Tag || part is List<Tag> || part is any[])
            {
                made.children = Element.kids(children);
                return made;
            }

            value = value + words(part);
        }

        return made.prop("value", value);
    }

    private function words(part): string
    {
        if (part == null) { return ""; }
        if (part is string text) { return text; }
        return "" + part;
    }

    /** Pressable's `style` as a function of its state, as React Native's: `({ pressed }) => pressed ? styles.down : styles.up`. */
    public type PressableStyle = (state: PressableStateCallbackType) => any;

    /**
     * What a Pressable takes: React Native's PressableProps (a View's, and its press props), and ASL's own looks
     * (`pressedStyle`, `hoverStyle`, `focusedStyle`), `autoFocus` and keys.
     */
    public type PressableProps = Omit<ViewProps, "style"> & {
        /**
         * Its style, or a function of its state giving it: `({ pressed }) => pressed ? styles.down : styles.up` (asked
         * once for each state; the looks change natively).
         */
        style?: PressableStyle | any,
        /** Android: no sound on a press. */
        android_disableSound?: bool,
        /** Android: the ripple drawn on a press. */
        android_ripple?: any,
        /** Whether a press that leaves it is cancelled. */
        cancelable?: bool,
        /** How long, in milliseconds, before `onHoverIn`. */
        delayHoverIn?: int,
        /** How long, in milliseconds, before `onHoverOut`. */
        delayHoverOut?: int,
        /** How long, in milliseconds, a press is held to be a long press (500). */
        delayLongPress?: int,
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
        /** For tests: drawn pressed. */
        testOnly_pressed?: bool,
        /** How long, in milliseconds, before a press starts. */
        unstable_pressDelay?: int,

        /** How it looks while held (natively: no render). */
        pressedStyle?,
        /** How it looks while the pointer is over it. */
        hoverStyle?,
        /** How it looks while it has the focus (by default ringed while the person steers by the focus). */
        focusedStyle?,
        /** Gets the focus as it is made: a menu's first button, where a gamepad starts. */
        autoFocus?: bool,
        /**
         * A key goes down while it (or what is in it) has the focus: `e["key"]` is "Enter", "I", "GamepadA",
         * "GamepadDpadUp"...
         */
        onKeyDown?: Events.HandlerOf,
        /** A key comes up while it (or what is in it) has the focus. */
        onKeyUp?: Events.HandlerOf,
    };

    // The style a Pressable's style function gives in a state
    private function styleIn(style: PressableStyle, pressed: bool, hovered: bool, focused: bool): any
    {
        const state: PressableStateCallbackType = { pressed: pressed, hovered: hovered, focused: focused };
        return style(state);
    }

    /**
     * Anything pressable, React Native's Pressable: its children are what it shows, its handlers are told a
     * GestureResponderEvent (`onPress={e => at(e.nativeEvent.locationX)}`, or `onPress={() => go()}`). `style` may be a
     * function of its state (`({ pressed }) => [styles.btn, pressed && styles.down]`): it is asked once for each of them,
     * and the looks change natively, with no render. `pressedStyle`, `hoverStyle` and `focusedStyle` are those looks
     * written apart; `onLongPress` after `delayLongPress` milliseconds held, and then no `onPress`. With an `onPress` it is
     * reached by the focus too — Tab, the arrows, a gamepad's d-pad and left stick — and confirming it (Enter, Space, a
     * gamepad's A) presses it; while the person steers by the focus it is ringed, unless `focusedStyle` says how it
     * looks. `autoFocus` gives it the focus when made (a menu's first button, where a gamepad starts);
     * `focusable={false}` keeps the focus off it (a game's HUD button, pressed by touch or by its own key, never steered
     * to). `onKeyDown` / `onKeyUp` hear keys while it (or what is in it) has the focus: `e["key"]` is "Enter", "I",
     * "GamepadA", "GamepadDpadUp"...
     *
     * @example
     * <Pressable onPress={() => count.set(c => c + 1)} style={({ pressed }) => ({ opacity: pressed ? 0.6 : 1 })}><Text>Add</Text></Pressable>
     */
    public function Pressable({
        key = "", style = null, className = "", children = null, focusable = true, onBlur = null, onFocus = null, onLayout = null,
        onPointerDown = null, onPointerEnter = null, onPointerLeave = null, onPointerMove = null, onPointerUp = null,
        onTouchEnd = null, onTouchMove = null, onTouchStart = null, pointerEvents = "",
        delayLongPress = 500, disabled = false, onLongPress = null, onPress = null, onPressIn = null, onPressOut = null,
        cls = "", anchor = "", enter = null, exit = null, animate = null, onHoverIn = null, onHoverOut = null,
        pressedStyle = null, hoverStyle = null, focusedStyle = null, autoFocus = false, onKeyDown = null, onKeyUp = null,
    }: PressableProps): Tag
    {
        // React Native's style function: its look at rest, and held, hovered and focused
        let base = style;
        let pressedLook = pressedStyle;
        let hoverLook = hoverStyle;
        let focusedLook = focusedStyle;
        if (style is PressableStyle stateful)
        {
            base = styleIn(stateful, false, false, false);
            if (pressedLook == null) { pressedLook = styleIn(stateful, true, false, false); }
            if (hoverLook == null) { hoverLook = styleIn(stateful, false, true, false); }
            if (focusedLook == null) { focusedLook = styleIn(stateful, false, false, true); }
        }

        // The className's states: active: while held, hover:, focus:, and disabled: over the rest while disabled
        const tailwind = Tailwind.styles(className);
        const own = disabled && tailwind.disabledStyle != null ? [tailwind.style, tailwind.disabledStyle, base] : classed(base, className);
        const made = Box("pressable", key, cls, own, enter, exit, animate);
        if (disabled) { made.prop("disabled", true); }
        const pressed = stated(pressedLook, tailwind.pressedStyle);
        const hovered = stated(hoverLook, tailwind.hoverStyle);
        const focused = stated(focusedLook, tailwind.focusedStyle);
        if (pressed != null) { made.prop("pressedStyle", pressed); }
        if (hovered != null) { made.prop("hoverStyle", hovered); }
        if (focused != null) { made.prop("focusedStyle", focused); }
        if (pointerEvents.length > 0) { made.prop("pointerEvents", pointerEvents); }
        if (anchor.length > 0) { made.prop("anchor", anchor); }
        if (autoFocus) { made.prop("autoFocus", true); }
        if (!focusable) { made.prop("focusable", false); }
        if (onFocus != null) { made.prop("onFocus", onFocus); }
        if (onBlur != null) { made.prop("onBlur", onBlur); }
        if (onKeyDown != null) { made.prop("onKeyDown", onKeyDown); }
        if (onKeyUp != null) { made.prop("onKeyUp", onKeyUp); }
        if (onLongPress != null) { made.prop("onLongPress", onLongPress).prop("delayLongPress", delayLongPress); }
        if (onPress != null) { made.prop("onPress", onPress); }
        if (onPressIn != null) { made.prop("onPressIn", onPressIn); }
        if (onPressOut != null) { made.prop("onPressOut", onPressOut); }
        if (onHoverIn != null) { made.prop("onHoverIn", onHoverIn); }
        if (onHoverOut != null) { made.prop("onHoverOut", onHoverOut); }
        if (onLayout != null) { made.prop("onLayout", onLayout); }
        if (onPointerDown != null) { made.prop("onPointerDown", onPointerDown); }
        if (onPointerEnter != null) { made.prop("onPointerEnter", onPointerEnter); }
        if (onPointerLeave != null) { made.prop("onPointerLeave", onPointerLeave); }
        if (onPointerMove != null) { made.prop("onPointerMove", onPointerMove); }
        if (onPointerUp != null) { made.prop("onPointerUp", onPointerUp); }
        if (onTouchStart != null) { made.prop("onTouchStart", onTouchStart); }
        if (onTouchMove != null) { made.prop("onTouchMove", onTouchMove); }
        if (onTouchEnd != null) { made.prop("onTouchEnd", onTouchEnd); }
        made.children = Element.kids(children);
        return made;
    }

    /** What a TouchableOpacity takes: React Native's (a View's, its press props, `activeOpacity`), and ASL's looks. */
    public type TouchableOpacityProps = ViewProps & {
        /** How see-through it is while held (0.2). */
        activeOpacity?: float,
        /** How long, in milliseconds, a press is held to be a long press (500). */
        delayLongPress?: int,
        /** How long, in milliseconds, before `onPressIn`. */
        delayPressIn?: int,
        /** How long, in milliseconds, before `onPressOut`. */
        delayPressOut?: int,
        /** Greyed out, and pressing it does nothing. */
        disabled?: bool,
        /** Android TV: the id of what the focus goes to below it. */
        nextFocusDown?: int,
        /** Android TV: the id of what the focus goes to next. */
        nextFocusForward?: int,
        /** Android TV: the id of what the focus goes to left of it. */
        nextFocusLeft?: int,
        /** Android TV: the id of what the focus goes to right of it. */
        nextFocusRight?: int,
        /** Android TV: the id of what the focus goes to above it. */
        nextFocusUp?: int,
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

        /** How it looks while it has the focus (by default ringed while the person steers by the focus). */
        focusedStyle?,
        /** Gets the focus as it is made: a menu's first button, where a gamepad starts. */
        autoFocus?: bool,
    };

    /** A Pressable that dims to `activeOpacity` while held. */
    public function TouchableOpacity({
        key = "", style = null, className = "", cls = "", disabled = false, activeOpacity = 0.2f, focusedStyle = null,
        autoFocus = false, delayLongPress = 500, onPress = null, onLongPress = null, onPressIn = null, onPressOut = null,
        onFocus = null, onBlur = null, onLayout = null, children = null,
    }: TouchableOpacityProps): Tag
    {
        const pressed = activeOpacity == 0.2f ? touched : { opacity: activeOpacity };
        return Pressable({ key, style, className, cls, disabled, pressedStyle: pressed, focusedStyle, autoFocus, delayLongPress,
            onPress, onLongPress, onPressIn, onPressOut, onFocus, onBlur, onLayout, children });
    }

    /** What a Button takes besides its title. */
    public type ButtonProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /**
         * Tailwind classes: `"flex-1 items-center bg-slate-900 p-4"`, with `dark:`, `md:`, `landscape:`, `ios:`... (and
         * `hover:` `active:` `focus:` `disabled:` on what is pressed). `style` wins over them.
         */
        className?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /** The button's colour. */
        color?: string,
        /** Greyed out, and pressing it does nothing. */
        disabled?: bool,
        /** Pressed: a tap, a click, or Enter / a gamepad's A while it has the focus. */
        onPress?: Events.GestureHandler,
        /** What a screen reader reads for it (its title by default). */
        accessibilityLabel?: string,
        /** What happens when it is used, read after its label. */
        accessibilityHint?: string,
        /** It is one element to a screen reader. */
        accessible?: bool,
        /** Whether the focus reaches it. */
        focusable?: bool,
        /** Android TV: the id of what the focus goes to below it. */
        nextFocusDown?: int,
        /** Android TV: the id of what the focus goes to next. */
        nextFocusForward?: int,
        /** Android TV: the id of what the focus goes to left of it. */
        nextFocusLeft?: int,
        /** Android TV: the id of what the focus goes to right of it. */
        nextFocusRight?: int,
        /** Android TV: the id of what the focus goes to above it. */
        nextFocusUp?: int,
        /** What a test finds it by. */
        testID?: string,
        /** Android: no sound on a press. */
        touchSoundDisabled?: bool,
    };

    /**
     * Frame's button: a title, pressed.
     *
     * @param title What it says.
     * @example
     * <Button title="Play" onPress={start} />
     */
    public function Button(title: string, {
        key = "", style = null, className = "", cls = "", color = "", disabled = false, onPress = null,
    }: ButtonProps): Tag
    {
        const made = Box("button", key, cls, classed(style, className), null, null, null);
        made.prop("title", title);
        if (color.length > 0) { made.prop("color", color); }
        if (disabled) { made.prop("disabled", true); }
        if (onPress != null) { made.prop("onPress", onPress); }
        return made;
    }

    /** What a Modal takes: React Native's ModalProps. */
    public type ModalProps = ViewProps & {
        /** Controls whether the modal can be dismissed by swiping down on iOS. */
        allowSwipeDismissal?: bool,
        /** React Native's. */
        animated?: bool,
        /** The `animationType` prop controls how the modal animates. */
        animationType?: "none" | "slide" | "fade",
        /** The `backdropColor` props sets the background color of the modal's container. */
        backdropColor?: string,
        /** Controls whether to force hardware acceleration for the underlying window. */
        hardwareAccelerated?: bool,
        /** Determines whether your modal should go under the system navigationbar. */
        navigationBarTranslucent?: bool,
        /** The `onDismiss` prop allows passing a function that will be called once the modal has been dismissed. */
        onDismiss?: Events.Handler,
        /**
         * The `onOrientationChange` callback is called when the orientation changes while the modal is being
         * displayed.
         */
        onOrientationChange?: Events.NativeHandler,
        /**
         * The `onRequestClose` callback is called when the user taps the hardware back button on Android, dismisses
         * the sheet using a gesture on iOS (when `allowSwipeDismissal` is set to true) or the menu button on Apple TV.
         */
        onRequestClose?: Events.NativeHandler,
        /** The `onShow` prop allows passing a function that will be called once the modal has been shown. */
        onShow?: Events.NativeHandler,
        /** The `presentationStyle` determines the style of modal to show */
        presentationStyle?: "fullScreen" | "pageSheet" | "formSheet" | "overFullScreen",
        /** Determines whether your modal should go under the system statusbar. */
        statusBarTranslucent?: bool,
        /** The `supportedOrientations` prop allows the modal to be rotated to any of the specified orientations. */
        supportedOrientations?: any,
        /** The `transparent` prop determines whether your modal will fill the entire view. */
        transparent?: bool,
        /** The `visible` prop determines whether your modal is visible. */
        visible?: bool,
    };

    /**
     * Over everything: its children on a screen of their own, presented by Frame's screen
     * stack while `visible` (and taken away, with the same animation, when not). `animationType` "fade",
     * "slide", "zoom" or "none"; `onRequestClose` hears the back key.
     *
     * @example
     * <Modal visible={open.value} onRequestClose={() => open.set(false)}><Dialog /></Modal>
     */
    public function Modal({
        key = "", visible = true, animationType = "fade", onRequestClose = null, children = null,
    }: ModalProps): Tag
    {
        const made = new Tag("modal", key);
        made.prop("visible", visible).prop("animationType", animationType);
        if (onRequestClose != null) { made.prop("onRequestClose", onRequestClose); }
        made.children = Element.kids(children);
        return made;
    }

    /** What a ScrollView takes: React Native's ScrollViewProps (a View's, and its scrolling), and ASL's own. */
    public type ScrollViewProps = ViewProps & {
        /** The style of what it holds, which scrolls: `{ padding: 16, gap: 8 }`. */
        contentContainerStyle?,
        /** Tailwind classes for what it holds. */
        contentContainerClassName?: string,
        /** Scrolls sideways. */
        horizontal?: bool,
        /**
         * Told where it is as it scrolls: `e.nativeEvent.contentOffset.y`. An `Events.HandlerOf` is told
         * `{ contentOffset, contentSize, layoutMeasurement }` as it is.
         */
        onScroll?: Events.ScrollHandler | Events.HandlerOf,
        /** The scroll bar while it scrolls sideways. */
        showsHorizontalScrollIndicator?: bool,
        /** The scroll bar while it scrolls up and down. */
        showsVerticalScrollIndicator?: bool,
        /**
         * When true the scroll view bounces horizontally when it reaches the end even if the content is smaller than
         * the scroll view itself.
         */
        alwaysBounceHorizontal?: bool,
        /**
         * When true the scroll view bounces vertically when it reaches the end even if the content is smaller than the
         * scroll view itself.
         */
        alwaysBounceVertical?: bool,
        /**
         * Controls whether iOS should automatically adjust the content inset for scroll views that are placed behind a
         * navigation bar or tab bar/ toolbar.
         */
        automaticallyAdjustContentInsets?: bool,
        /**
         * Controls whether the ScrollView should automatically adjust its contentInset and scrollViewInsets when the
         * Keyboard changes its size.
         */
        automaticallyAdjustKeyboardInsets?: bool,
        /** Controls whether iOS should automatically adjust the scroll indicator insets. */
        automaticallyAdjustsScrollIndicatorInsets?: bool,
        /**
         * When true the scroll view bounces when it reaches the end of the content if the content is larger than the
         * scroll view along the axis of the scroll direction.
         */
        bounces?: bool,
        /**
         * When true gestures can drive zoom past min/max and the zoom will animate to the min/max value at gesture end
         * otherwise the zoom will not exceed the limits.
         */
        bouncesZoom?: bool,
        /** When false once tracking starts won't try to drag if the touch moves. */
        canCancelContentTouches?: bool,
        /**
         * When true the scroll view automatically centers the content when the content is smaller than the scroll view
         * bounds; when the content is larger than the scroll view this property has no effect.
         */
        centerContent?: bool,
        /** The amount by which the scroll view content is inset from the edges of the scroll view. */
        contentInset?: any,
        /** This property specifies how the safe area insets are used to modify the content area of the scroll view. */
        contentInsetAdjustmentBehavior?: "always" | "never" | "automatic" | "scrollableAxes",
        /** Used to manually set the starting scroll offset. */
        contentOffset?: any,
        /**
         * A floating-point number that determines how quickly the scroll view decelerates after the user lifts their
         * finger.
         */
        decelerationRate?: any,
        /** When true the ScrollView will try to lock to only vertical or horizontal scrolling while dragging. */
        directionalLockEnabled?: bool,
        /**
         * When true, the scroll view stops on the next index (in relation to scroll position at release) regardless of
         * how fast the gesture is.
         */
        disableIntervalMomentum?: bool,
        /**
         * When true, the default JS pan responder on the ScrollView is disabled, and full control over touches inside
         * the ScrollView is left to its child components.
         */
        disableScrollViewPanResponder?: bool,
        /** Sometimes a scrollview takes up more space than its content fills. */
        endFillColor?: string,
        /** Controls the fading effect at the edges of the scroll content. */
        fadingEdgeLength?: any,
        /** The style of the scroll indicators. */
        indicatorStyle?: "default" | "black" | "white",
        /** A ref to the inner View element of the ScrollView. */
        innerViewRef?: any,
        /** If sticky headers should stick at the bottom instead of the top of the ScrollView. */
        invertStickyHeaders?: bool,
        /** Determines whether the keyboard gets dismissed in response to a drag. */
        keyboardDismissMode?: "none" | "interactive" | "on-drag",
        /** Determines when the keyboard should stay visible after a tap. */
        keyboardShouldPersistTaps?: any,
        /**
         * When set, the scroll view will adjust the scroll position so that the first child that is currently visible
         * and at or beyond minIndexForVisible will not change position.
         */
        maintainVisibleContentPosition?: any,
        /** The maximum allowed zoom scale. */
        maximumZoomScale?: double,
        /** The minimum allowed zoom scale. */
        minimumZoomScale?: double,
        /** Enables nested scrolling for Android API level 21+. */
        nestedScrollEnabled?: bool,
        /** Called when scrollable content view of the ScrollView changes. */
        onContentSizeChange?: any,
        /** Fires when scroll view has begun moving */
        onMomentumScrollBegin?: Events.ScrollHandler,
        /** Fires when scroll view has finished moving */
        onMomentumScrollEnd?: Events.ScrollHandler,
        /** Called when a scrolling animation ends. */
        onScrollAnimationEnd?: Events.Handler,
        /** Fires if a user initiates a scroll gesture. */
        onScrollBeginDrag?: Events.ScrollHandler,
        /** Fires when a user has finished scrolling. */
        onScrollEndDrag?: Events.ScrollHandler,
        /** Fires when the scroll view scrolls to top after the status bar has been tapped */
        onScrollToTop?: Events.ScrollHandler,
        /** Used to override default value of overScroll mode. */
        overScrollMode?: "auto" | "always" | "never",
        /** When true the scroll view stops on multiples of the scroll view's size when scrolling. */
        pagingEnabled?: bool,
        /** Causes the scrollbars not to turn transparent when they are not in use. */
        persistentScrollbar?: bool,
        /** When true, ScrollView allows use of pinch gestures to zoom in and out. */
        pinchGestureEnabled?: bool,
        /** A RefreshControl component, used to provide pull-to-refresh functionality for the ScrollView. */
        refreshControl?: any,
        /** When false, the content does not scroll. */
        scrollEnabled?: bool,
        /** Limits how often scroll events will be fired while scrolling, specified as a time interval in ms. */
        scrollEventThrottle?: int,
        /** The amount by which the scroll view indicators are inset from the edges of the scroll view. */
        scrollIndicatorInsets?: any,
        /** Tag used to log scroll performance on this scroll view. */
        scrollPerfTag?: string,
        /** When true the scroll view scrolls to top when the status bar is tapped. */
        scrollsToTop?: bool,
        /** When true, the scroll view can be programmatically scrolled beyond its content size. */
        scrollToOverflowEnabled?: bool,
        /** A ref to the Native ScrollView component. */
        scrollViewRef?: any,
        /**
         * When `snapToInterval` is set, `snapToAlignment` will define the relationship of the snapping to the scroll
         * view.
         */
        snapToAlignment?: "start" | "center" | "end",
        /** Use in conjunction with `snapToOffsets`. */
        snapToEnd?: bool,
        /** When set, causes the scroll view to stop at multiples of the value of `snapToInterval`. */
        snapToInterval?: double,
        /** When set, causes the scroll view to stop at the defined offsets. */
        snapToOffsets?: double[],
        /** Use in conjunction with `snapToOffsets`. */
        snapToStart?: bool,
        /**
         * A React Component that will be used to render sticky headers, should be used together with
         * stickyHeaderIndices.
         */
        StickyHeaderComponent?: any,
        /** When true, Sticky header is hidden when scrolling down, and dock at the top when scrolling up. */
        stickyHeaderHiddenOnScroll?: bool,
        /** An array of child indices determining which children get docked to the top of the screen when scrolling. */
        stickyHeaderIndices?: double[],
        /** The current scale of the scroll view content. */
        zoomScale?: double,

        /** The arrows and the d-pad move the focus through what it holds, scrolling it along (true). */
        focusGroup?: bool,
    };

    /**
     * A box that scrolls what is in it (give it a size); `contentContainerStyle` styles the content With keys or a
     * gamepad it is one stop (`focusGroup`, the default): a confirm (A) enters it — its first control focused, or with
     * nothing focusable in it the arrows scroll it — and back (B) leaves it. `focusGroup={false}`: what is in it is
     * reached straight away (a settings list), and with nothing focusable it is passed by.
     */
    public function ScrollView({
        key = "", style = null, className = "", cls = "", horizontal = false, contentContainerStyle = null, contentContainerClassName = "",
        focusGroup = true, showsVerticalScrollIndicator = true, showsHorizontalScrollIndicator = true, onScroll = null, onLayout = null,
        children = null,
    }: ScrollViewProps): Tag
    {
        const made = Box("scrollview", key, cls, classed(style, className), null, null, null);
        if (horizontal) { made.prop("horizontal", true); }
        if (onScroll != null) { made.prop("onScroll", onScroll); }
        if (onLayout != null) { made.prop("onLayout", onLayout); }
        // Its scroll indicator, shown while it scrolls as React Native's, or not at all
        if (horizontal ? !showsHorizontalScrollIndicator : !showsVerticalScrollIndicator) { made.prop("showsVerticalScrollIndicator", false); }
        if (!focusGroup) { made.prop("focusGroup", false); }
        const content = classed(contentContainerStyle, contentContainerClassName);
        if (content != null) { made.prop("contentContainerStyle", content); }
        made.children = Element.kids(children);
        return made;
    }

    /**
     * React Native's FlatList props. `data` is a list or an array; `renderItem` gets { item, index } (React Native's
     * ListRenderItemInfo); `itemHeight` (every row's height) and `variableHeights` (rows measured one by one) are
     * Frame's.
     */
    public type FlatListProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /** The items: a list or an array. */
        data: any,
        /**
         * Makes a row: `info => <Row item={info.item} />` with `{ item, index }`. Drawn, not mounted: no hooks in it,
         * but components inside it are fine.
         */
        renderItem: (info: any) => Tag,
        /** A row's key from its item and index: `(item, i) => item.id`. */
        keyExtractor?: (item: any, index: int) => string,
        /** Drawn between rows: `() => <View style={styles.line} />`. */
        ItemSeparatorComponent?: () => Tag,
        /** Drawn above the rows. */
        ListHeaderComponent?: Tag,
        /** Drawn below the rows. */
        ListFooterComponent?: Tag,
        /** Drawn instead when there are no items. */
        ListEmptyComponent?: Tag,
        /** The rows near the end are asked for: load more. Once for each length of `data`. */
        onEndReached?: Events.Handler,
        /** How near the end, in visible lengths (0.5). */
        onEndReachedThreshold?: double,
        /** Something else the rows show: when it changes they are drawn again. */
        extraData?: any,
        /** Lays out (and scrolls) left to right instead of top to bottom. */
        horizontal?: bool,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /**
         * Tailwind classes: `"flex-1 items-center bg-slate-900 p-4"`, with `dark:`, `md:`, `landscape:`, `ios:`... (and
         * `hover:` `active:` `focus:` `disabled:` on what is pressed). `style` wins over them.
         */
        className?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /**
         * Every row's height (React Native's getItemLayout): only the rows in sight cost anything. Without it rows are
         * measured.
         */
        itemHeight?: float,
        /** Rows of this many items: a grid (1). */
        numColumns?: int,
        /** The space between rows (and columns), in pixels. */
        gap?: float,
        /** Rows of their own heights, measured one by one. */
        variableHeights?: bool,
        /**
         * One stop for keys and a gamepad (the default): confirm (A) enters it, back (B) leaves it. `false`: what is in
         * it is reached straight away.
         */
        focusGroup?: bool,
        /** A row pressed: its index. */
        onPressItem?: Events.IntHandler,
        /** The pointer on a row, or the focus reaching it: its index; -1 when the pointer leaves the rows (a grid's tooltip). */
        onHoverItem?: Events.IntHandler,
    };

    /**
     * A long list, virtualized by Frame (its FastList, or its ListView with `variableHeights`): 10 000 rows cost what
     * the ones in sight do. Rows are drawn as `renderItem({ item, index })` makes them when they come into sight
     * (not mounted: no hooks in a row); `onEndReached` is called when the rows near the end are asked for, once for
     * each length of `data`. `onPressItem(index)` hears a row pressed.
     *
     * @example
     * <FlatList data={items} keyExtractor={(item, i) => item.id} renderItem={info => <Row item={info.item} />} />
     */
    public function FlatList({
        key = "", data, renderItem, keyExtractor = null, ItemSeparatorComponent = null, ListHeaderComponent = null,
        ListFooterComponent = null, ListEmptyComponent = null, onEndReached = null, onEndReachedThreshold = 0.5, extraData = null,
        horizontal = false, style = null, className = "", cls = "", itemHeight = 0.0f, numColumns = 1, gap = 0.0f, variableHeights = false,
        focusGroup = true, onPressItem = null, onHoverItem = null,
    }: FlatListProps): Tag
    {
        const items: any = data;
        const count: int = items == null ? 0 : (items is any[] array ? array.length : items.count());
        if (count == 0 && ListEmptyComponent != null)
        {
            return Lists.framed(key, classed(style, className), cls, ListHeaderComponent, ListEmptyComponent, ListFooterComponent);
        }

        // The rows near the end, in rows: the threshold is in visible lengths, ten rows taken as one
        const nearEnd = Math.max(1, Math.roundToInt((float)(onEndReachedThreshold * 10.0)));
        let reachedFor = -1;
        const rows: Screens.RowRenderer = (index: int) => {
            if (onEndReached != null && index >= count - nearEnd && reachedFor != count)
            {
                reachedFor = count;
                onEndReached();
            }
            const item = items[index];
            // Its components rendered (`<Item row={item} />`): a row is drawn, not mounted
            const made = Components.expand(renderItem({ item, index }));
            if (made != null && keyExtractor != null) { made.key = keyExtractor(item, index); }
            if (index == 0 || ItemSeparatorComponent == null) { return made; }
            const joined = View({ children: [Components.expand(ItemSeparatorComponent()), made] });
            if (made != null) { joined.key = made.key; }
            return joined;
        };
        // Rows of their own heights, measured as React Native's are; `itemHeight` (React Native's getItemLayout) makes them
        // all that tall, which costs only the rows in sight however many there are
        const measured = variableHeights || itemHeight <= 0.0f;
        const list = Box(measured ? "listview" : "flatlist", ListHeaderComponent == null && ListFooterComponent == null ? key : "", cls, classed(style, className), null, null, null);
        list.prop("rows", rows).prop("count", count).prop("rowHeight", itemHeight > 0.0f ? itemHeight : 40.0f).prop("columns", numColumns).prop("gap", gap);
        if (horizontal) { list.prop("horizontal", true); }
        if (onPressItem != null) { list.prop("onPressItem", onPressItem); }
        if (onHoverItem != null) { list.prop("onHoverItem", onHoverItem); }
        if (!focusGroup) { list.prop("focusGroup", false); }
        if (ListHeaderComponent == null && ListFooterComponent == null) { return list; }
        return Lists.framed(key, null, "", ListHeaderComponent, list, ListFooterComponent);
    }

    /** How a FlatList is put together. Not for apps. */
    public static class Lists
    {
        /**
         * A list between its header and footer.
         *
         * @param key Its key.
         * @param style Its style.
         * @param cls Its classes.
         * @param header Above.
         * @param body The list.
         * @param footer Below.
         * @returns The three in a View.
         */
        public static function framed(key: string, style, cls: string, header: Tag, body: Tag, footer: Tag): Tag
        {
            const made = Box("view", key, cls, style, null, null, null);
            made.children = Element.kids([header, body, footer]);
            return made;
        }
    }

    /** What a TextInput takes: React Native's TextInputProps (a View's, and its text editing), and ASL's own. */
    public type TextInputProps = Omit<ViewProps, "onFocus" | "onBlur"> & {
        /** Gets the focus as it is made (a gamepad's opens the on-screen keyboard). */
        autoFocus?: bool,
        /** Whether it can be typed into (true). */
        editable?: bool,
        /** The keyboard a phone shows: "default", "numeric", "email-address", "phone-pad"... */
        keyboardType?: string,
        /** At most this many characters (0: any). */
        maxLength?: int,
        /** It loses the focus. */
        onBlur?: Events.FocusHandler,
        /** Its text changed: `e.nativeEvent.text`. */
        onChange?: Events.TextInputChangeHandler,
        /** Its text changed: the text. */
        onChangeText?: Events.TextHandler,
        /** The focus left it: `e.nativeEvent.text`. */
        onEndEditing?: Events.TextInputEndEditingHandler,
        /** It gets the focus. */
        onFocus?: Events.FocusHandler,
        /** A key typed into it: `e.nativeEvent.key` ("a", "Enter", "Backspace"). */
        onKeyPress?: Events.TextInputKeyPressHandler,
        /** Enter: `e.nativeEvent.text`; an `Events.TextHandler` is told the text. */
        onSubmitEditing?: Events.TextInputSubmitEditingHandler | Events.TextHandler,
        /** What it shows while empty. */
        placeholder?: string,
        /** Its characters hidden: a password. */
        secureTextEntry?: bool,
        /** Its text: set it from state, and hear changes with `onChangeText`. */
        value?: string,
        /** Specifies whether fonts should scale to respect Text Size accessibility settings. */
        allowFontScaling?: bool,
        /** Can tell TextInput to automatically capitalize certain characters. */
        autoCapitalize?: "none" | "sentences" | "words" | "characters",
        /** Specifies autocomplete hints for the system, so it can provide autofill. */
        autoComplete?: "off" | "email" | "additional-name" | "address-line1" | "address-line2" | "birthdate-day"
            | "birthdate-full" | "birthdate-month" | "birthdate-year" | "cc-csc" | "cc-exp" | "cc-exp-day"
            | "cc-exp-month" | "cc-exp-year" | "cc-number" | "cc-name" | "cc-given-name" | "cc-middle-name"
            | "cc-family-name" | "cc-type" | "country" | "current-password" | "family-name" | "gender" | "given-name"
            | "honorific-prefix" | "honorific-suffix" | "name" | "name-family" | "name-given" | "name-middle"
            | "name-middle-initial" | "name-prefix" | "name-suffix" | "new-password" | "nickname" | "one-time-code"
            | "organization" | "organization-title" | "password" | "password-new" | "postal-address"
            | "postal-address-country" | "postal-address-extended" | "postal-address-extended-postal-code"
            | "postal-address-locality" | "postal-address-region" | "postal-code" | "street-address" | "sms-otp" | "tel"
            | "tel-country-code" | "tel-national" | "tel-device" | "url" | "username" | "username-new",
        /** If false, disables auto-correct. */
        autoCorrect?: bool,
        /** If `true`, the text field will blur when submitted. */
        blurOnSubmit?: bool,
        /** If true, caret is hidden. */
        caretHidden?: bool,
        /**
         * enum('never', 'while-editing', 'unless-editing', 'always') When the clear button should appear on the right
         * side of the text view
         */
        clearButtonMode?: "always" | "never" | "while-editing" | "unless-editing",
        /** If true, clears the text field automatically when editing begins */
        clearTextOnFocus?: bool,
        /** If true, context menu is hidden. */
        contextMenuHidden?: bool,
        /** When provided it will set the color of the cursor (or "caret") in the component. */
        cursorColor?: string,
        /** Determines the types of data converted to clickable URLs in the text input. */
        dataDetectorTypes?: any,
        /** Provides an initial value that will change when the user starts typing. */
        defaultValue?: string,
        /** When false, if there is a small amount of space available around a text input (e.g. */
        disableFullscreenUI?: bool,
        /** If true, the keyboard shortcuts (undo/redo and copy buttons) are disabled. */
        disableKeyboardShortcuts?: bool,
        /**
         * If true, the keyboard disables the return key when there is no text and automatically enables it when there
         * is text.
         */
        enablesReturnKeyAutomatically?: bool,
        /** Determines what text should be shown to the return key on virtual keyboards. */
        enterKeyHint?: any,
        /**
         * Determines whether the individual fields in your app should be included in a view structure for autofill
         * purposes on Android API Level 26+.
         */
        importantForAutofill?: "auto" | "yes" | "no" | "noExcludeDescendants" | "yesExcludeDescendants",
        /** If defined, the provided image resource will be rendered on the left. */
        inlineImageLeft?: string,
        /** Padding between the inline image, if any, and the text input itself. */
        inlineImagePadding?: double,
        /** An optional label that overrides the default input accessory view button label. */
        inputAccessoryViewButtonLabel?: string,
        /** Used to connect to an InputAccessoryView. */
        inputAccessoryViewID?: string,
        /** Works like the inputmode attribute in HTML, it determines which keyboard to open, e.g. */
        inputMode?: any,
        /** Determines the color of the keyboard. */
        keyboardAppearance?: "default" | "light" | "dark",
        /** Set line break mode on iOS. */
        lineBreakModeIOS?: "head" | "middle" | "tail" | "clip" | "wordWrapping" | "char",
        /** Set line break strategy on iOS. */
        lineBreakStrategyIOS?: "none" | "standard" | "hangul-word" | "push-out",
        /** Specifies largest possible scale a font can reach when allowFontScaling is enabled. */
        maxFontSizeMultiplier?: double,
        /** If true, the text input can be multiple lines. */
        multiline?: bool,
        /** Sets the number of lines for a TextInput. */
        numberOfLines?: int,
        /** Callback that is called when the text input's content size changes. */
        onContentSizeChange?: Events.TextInputContentSizeChangeHandler,
        /** Called when a single tap gesture is detected. */
        onPress?: Events.GestureHandler,
        /** Callback that is called when a touch is engaged. */
        onPressIn?: Events.GestureHandler,
        /** Callback that is called when a touch is released. */
        onPressOut?: Events.GestureHandler,
        /** Invoked on content scroll with `{ nativeEvent: { contentOffset: { x, y } } }`. */
        onScroll?: Events.TextInputScrollHandler,
        /** Callback that is called when the text input selection is changed. */
        onSelectionChange?: Events.TextInputSelectionChangeHandler,
        /** Provide rules for your password. */
        passwordRules?: string,
        /** The text color of the placeholder string */
        placeholderTextColor?: string,
        /** If `true`, text is not editable. */
        readOnly?: bool,
        /** If `true`, allows TextInput to pass touch events to the parent component. */
        rejectResponderTermination?: bool,
        /** Sets the return key to the label. */
        returnKeyLabel?: string,
        /**
         * enum('default', 'go', 'google', 'join', 'next', 'route', 'search', 'send', 'yahoo', 'done', 'emergency-
         * call') Determines how the return key should look.
         */
        returnKeyType?: any,
        /** If false, scrolling of the text view will be disabled. */
        scrollEnabled?: bool,
        /** The start and end of the text input's selection. */
        selection?: any,
        /** The highlight (and cursor on ios) color of the text input */
        selectionColor?: string,
        /** When provided it will set the color of the selection handles when highlighting text. */
        selectionHandleColor?: string,
        /**
         * See DocumentSelectionState.js, some state that is responsible for maintaining selection information for a
         * document
         */
        selectionState?: any,
        /** If true, all text will automatically be selected on focus */
        selectTextOnFocus?: bool,
        /** When false, it will prevent the soft keyboard from showing when the field is focused. */
        showSoftInputOnFocus?: bool,
        /**
         * If `false`, the iOS system will not insert an extra space after a paste operation neither delete one or two
         * spaces after a cut or delete operation.
         */
        smartInsertDelete?: bool,
        /** If false, disables spell-check style (i.e. */
        spellCheck?: bool,
        /**
         * When the return key is pressed, For single line inputs: - `'newline`' defaults to `'blurAndSubmit'` -
         * `undefined` defaults to `'blurAndSubmit'` For multiline inputs: - `'newline'` adds a newline -...
         */
        submitBehavior?: any,
        /** Align the input text to the left, center, or right sides of the input field. */
        textAlign?: "center" | "left" | "right",
        /** Vertically align text when `multiline` is set to true */
        textAlignVertical?: "auto" | "center" | "top" | "bottom",
        /**
         * Set text break strategy on Android API Level 23+, possible values are simple, highQuality, balanced The
         * default value is simple.
         */
        textBreakStrategy?: "simple" | "highQuality" | "balanced",
        /**
         * Give the keyboard and the system information about the expected semantic meaning for the content that users
         * enter.
         */
        textContentType?: "none" | "name" | "nickname" | "password" | "username" | "flightNumber" | "URL"
            | "addressCity" | "addressCityAndState" | "addressState" | "countryName" | "creditCardNumber"
            | "creditCardExpiration" | "creditCardExpirationMonth" | "creditCardExpirationYear"
            | "creditCardSecurityCode" | "creditCardType" | "creditCardName" | "creditCardGivenName"
            | "creditCardMiddleName" | "creditCardFamilyName" | "emailAddress" | "familyName" | "fullStreetAddress"
            | "givenName" | "jobTitle" | "location" | "middleName" | "namePrefix" | "nameSuffix" | "organizationName"
            | "postalCode" | "streetAddressLine1" | "streetAddressLine2" | "sublocality" | "telephoneNumber"
            | "newPassword" | "oneTimeCode" | "birthdate" | "birthdateDay" | "birthdateMonth" | "birthdateYear"
            | "cellularEID" | "cellularIMEI" | "dateTime" | "shipmentTrackingNumber",
        /** The color of the textInput underline. */
        underlineColorAndroid?: string,
        /** Vertically align text when `multiline` is set to true */
        verticalAlign?: "auto" | "middle" | "top" | "bottom",

        /** Backing out of it (Escape, a gamepad's B). */
        onCancel?: Events.Handler,
    };

    /**
     * Typed into: `value` is what it shows (state), `onChangeText` hears every change,
     * `onSubmitEditing` the Enter
     * `keyboardType`: what a keyboard offers for it — "default", "numeric" (whole numbers), "decimal-pad",
     * "phone-pad", "email-address", "url" — the phone's own keyboard and the engine's on-screen one alike.
     *
     * @example
     * <TextInput value={name.value} onChangeText={t => name.set(t)} placeholder="Name" />
     */
    public function TextInput({
        key = "", style = null, className = "", cls = "", value = "", placeholder = "", secureTextEntry = false, maxLength = 0,
        editable = true, keyboardType = "", autoFocus = false, onChangeText = null, onSubmitEditing = null,
        onFocus = null, onBlur = null, onCancel = null, onChange = null, onEndEditing = null, onKeyPress = null, onLayout = null,
    }: TextInputProps): Tag
    {
        const made = Box("textinput", key, cls, classed(style, className), null, null, null);
        made.prop("value", value);
        if (autoFocus) { made.prop("autoFocus", true); }
        if (keyboardType.length > 0) { made.prop("keyboardType", keyboardType); }
        if (placeholder.length > 0) { made.prop("placeholder", placeholder); }
        if (secureTextEntry) { made.prop("secureTextEntry", true); }
        if (maxLength > 0) { made.prop("maxLength", maxLength); }
        if (!editable) { made.prop("editable", false); }
        if (onChangeText != null) { made.prop("onChangeText", onChangeText); }
        if (onSubmitEditing != null) { made.prop("onSubmitEditing", onSubmitEditing); }
        if (onFocus != null) { made.prop("onFocus", onFocus); }
        if (onBlur != null) { made.prop("onBlur", onBlur); }
        if (onCancel != null) { made.prop("onCancel", onCancel); }
        if (onChange != null) { made.prop("onChange", onChange); }
        if (onEndEditing != null) { made.prop("onEndEditing", onEndEditing); }
        if (onKeyPress != null) { made.prop("onKeyPress", onKeyPress); }
        if (onLayout != null) { made.prop("onLayout", onLayout); }
        return made;
    }

    /** What a Checkbox takes. */
    public type CheckboxProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /**
         * Tailwind classes: `"flex-1 items-center bg-slate-900 p-4"`, with `dark:`, `md:`, `landscape:`, `ios:`... (and
         * `hover:` `active:` `focus:` `disabled:` on what is pressed). `style` wins over them.
         */
        className?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /** Ticked or not. */
        value?: bool,
        /** The text beside it. */
        label?: string,
        /** Greyed out, and pressing it does nothing. */
        disabled?: bool,
        /** Ticked or unticked: the new value. */
        onValueChange?: Events.BoolHandler,
    };

    /** A box ticked or not, with its label (Frame's Checkbox). */
    public function Checkbox({
        key = "", style = null, className = "", cls = "", value = false, label = "", disabled = false, onValueChange = null,
    }: CheckboxProps): Tag
    {
        const made = Box("checkbox", key, cls, classed(style, className), null, null, null);
        made.prop("value", value).prop("label", label);
        if (disabled) { made.prop("disabled", true); }
        if (onValueChange != null) { made.prop("onValueChange", onValueChange); }
        return made;
    }

    /** What a RadioButton takes besides its group. */
    public type RadioButtonProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /**
         * Tailwind classes: `"flex-1 items-center bg-slate-900 p-4"`, with `dark:`, `md:`, `landscape:`, `ios:`... (and
         * `hover:` `active:` `focus:` `disabled:` on what is pressed). `style` wins over them.
         */
        className?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /** Whether this one is the chosen one. */
        selected?: bool,
        /** The text beside it. */
        label?: string,
        /** Greyed out, and pressing it does nothing. */
        disabled?: bool,
        /** This one is chosen. */
        onSelect?: Events.Handler,
    };

    /**
     * One of a group (Frame's RadioButton): radios with the same `group` exclude each other; `onSelect`
     * when this one is chosen.
     *
     * @param group The group it is one of: radios of a group exclude each other.
     */
    public function RadioButton(group: string, {
        key = "", style = null, className = "", cls = "", selected = false, label = "", disabled = false, onSelect = null,
    }: RadioButtonProps): Tag
    {
        const made = Box("radio", key, cls, classed(style, className), null, null, null);
        made.prop("group", group).prop("value", selected).prop("label", label);
        if (disabled) { made.prop("disabled", true); }
        if (onSelect != null) { made.prop("onSelect", onSelect); }
        return made;
    }

    /** What a Foldout takes besides its title. */
    public type FoldoutProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /**
         * Tailwind classes: `"flex-1 items-center bg-slate-900 p-4"`, with `dark:`, `md:`, `landscape:`, `ios:`... (and
         * `hover:` `active:` `focus:` `disabled:` on what is pressed). `style` wins over them.
         */
        className?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /** Its children shown (true) or folded away. */
        open?: bool,
        /** Opened or folded: whether open now. */
        onToggle?: Events.BoolHandler,
        /** What is inside it. */
        children?: any[],
    };

    /**
     * A section that folds (Frame's Foldout): a header with `title`, its children shown while `open`
     *
     * @param title Its header.
     */
    public function Foldout(title: string, {
        key = "", style = null, className = "", cls = "", open = true, onToggle = null, children = null,
    }: FoldoutProps): Tag
    {
        const made = Box("foldout", key, cls, classed(style, className), null, null, null);
        made.prop("title", title).prop("open", open);
        if (onToggle != null) { made.prop("onToggle", onToggle); }
        made.children = Element.kids(children);
        return made;
    }

    /** What a ProgressBar takes besides its value. */
    public type ProgressBarProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /**
         * Tailwind classes: `"flex-1 items-center bg-slate-900 p-4"`, with `dark:`, `md:`, `landscape:`, `ios:`... (and
         * `hover:` `active:` `focus:` `disabled:` on what is pressed). `style` wins over them.
         */
        className?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
    };

    /**
     * How far something has got, 0 to 1 (Frame's ProgressBar).
     *
     * @param value How far, 0 to 1.
     */
    public function ProgressBar(value: double, { key = "", style = null, className = "", cls = "" }: ProgressBarProps): Tag
    {
        const made = Box("progress", key, cls, classed(style, className), null, null, null);
        return made.prop("value", value);
    }

    /** What a NumberField takes besides its value. */
    public type NumberFieldProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /**
         * Tailwind classes: `"flex-1 items-center bg-slate-900 p-4"`, with `dark:`, `md:`, `landscape:`, `ios:`... (and
         * `hover:` `active:` `focus:` `disabled:` on what is pressed). `style` wins over them.
         */
        className?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /** The smallest value. */
        min?: double,
        /** The largest value. */
        max?: double,
        /** Whole numbers only. */
        wholeNumbers?: bool,
        /** Decimals shown (5). */
        precision?: int,
        /** Typed or dragged to a new value. */
        onValueChange?: Events.NumberHandler,
    };

    /**
     * A number typed or dragged (Frame's NumberField): between `min` and `max`, whole when `wholeNumbers`
     *
     * @param value The number.
     */
    public function NumberField(value: double, {
        key = "", style = null, className = "", cls = "", min = -1000000000.0, max = 1000000000.0, wholeNumbers = false, precision = 5,
        onValueChange = null,
    }: NumberFieldProps): Tag
    {
        const made = Box("number", key, cls, classed(style, className), null, null, null);
        made.prop("value", value).prop("min", min).prop("max", max).prop("precision", precision);
        if (wholeNumbers) { made.prop("wholeNumbers", true); }
        if (onValueChange != null) { made.prop("onValueChange", onValueChange); }
        return made;
    }

    /** What a VectorField takes besides its values. */
    public type VectorFieldProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /**
         * Tailwind classes: `"flex-1 items-center bg-slate-900 p-4"`, with `dark:`, `md:`, `landscape:`, `ios:`... (and
         * `hover:` `active:` `focus:` `disabled:` on what is pressed). `style` wins over them.
         */
        className?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /** Each number's label: `["X", "Y", "Z"]`. */
        labels?,
        /** One number changed: `(index, value)`. */
        onValueChange?: Events.VectorHandler,
    };

    /**
     * Several numbers side by side (Frame's VectorField): `values` an array ([x, y, z]), `labels` theirs;
     * `onValueChange(index, value)` when one changes.
     *
     * @param values The numbers: `[x, y, z]`.
     */
    public function VectorField(values, {
        key = "", style = null, className = "", cls = "", labels = null, onValueChange = null,
    }: VectorFieldProps): Tag
    {
        const made = Box("vector", key, cls, classed(style, className), null, null, null);
        made.prop("values", values);
        if (labels != null) { made.prop("labels", labels); }
        if (onValueChange != null) { made.prop("onValueChange", onValueChange); }
        return made;
    }

    /** What a Switch takes: React Native's SwitchProps (a View's, and its value), and ASL's `label`. */
    public type SwitchProps = ViewProps & {
        /** Greyed out, and turning it does nothing. */
        disabled?: bool,
        /** It turned: `e.nativeEvent.value`. */
        onChange?: Events.SwitchChangeHandler,
        /** It turned: on or off. */
        onValueChange?: Events.BoolHandler,
        /** On or off. */
        value?: bool,
        /** On iOS, custom color for the background. */
        ios_backgroundColor?: string,
        /** Background color when the switch is turned on. */
        onTintColor?: string,
        /** Color of the foreground switch grip. */
        thumbColor?: string,
        /** Color of the foreground switch grip. */
        thumbTintColor?: string,
        /** Background color when the switch is turned off. */
        tintColor?: string,
        /** Custom colors for the switch track Color when false and color when true */
        trackColor?: any,

        /** A text beside it. */
        label?: string,
    };

    /** On or off (Frame's toggle), with a label beside it when given. */
    public function Switch({
        key = "", style = null, className = "", cls = "", value = false, label = "", disabled = false, onValueChange = null,
        onChange = null,
    }: SwitchProps): Tag
    {
        const made = Box("switch", key, cls, classed(style, className), null, null, null);
        made.prop("value", value);
        if (label.length > 0) { made.prop("label", label); }
        if (disabled) { made.prop("disabled", true); }
        if (onValueChange != null) { made.prop("onValueChange", onValueChange); }
        if (onChange != null) { made.prop("onChange", onChange); }
        return made;
    }

    /** What a Slider takes. */
    public type SliderProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /**
         * Tailwind classes: `"flex-1 items-center bg-slate-900 p-4"`, with `dark:`, `md:`, `landscape:`, `ios:`... (and
         * `hover:` `active:` `focus:` `disabled:` on what is pressed). `style` wins over them.
         */
        className?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /** Where it is. */
        value?: float,
        /** The value at the left end (0). */
        minimumValue?: float,
        /** The value at the right end (1). */
        maximumValue?: float,
        /** Dragged: the new value. */
        onValueChange?: Events.FloatHandler,
    };

    /**
     * A value dragged between two ends (Frame's slider).
     *
     * @example
     * <Slider value={volume.value} onValueChange={v => volume.set(v)} />
     */
    public function Slider({
        key = "", style = null, className = "", cls = "", value = 0.0f, minimumValue = 0.0f, maximumValue = 1.0f, onValueChange = null,
    }: SliderProps): Tag
    {
        const made = Box("slider", key, cls, classed(style, className), null, null, null);
        made.prop("value", value).prop("min", minimumValue).prop("max", maximumValue);
        if (onValueChange != null) { made.prop("onValueChange", onValueChange); }
        return made;
    }

    /** What an Image takes: React Native's ImageProps (a View's, and its picture), and ASL's own. */
    public type ImageProps = ViewProps & {
        /** How it fills its box: "cover", "contain", "stretch", "repeat", "center". */
        resizeMode?: string,
        /** What it shows: a path or a URL, or React Native's `{ uri: "..." }`. */
        source?: any,
        /** What it shows: a path or a URL (as the web's `src`). */
        src?: string,
        /** Its colour over every opaque pixel. */
        tintColor?: string,
        /** The text that's read by the screen reader when the user interacts with the image. */
        alt?: string,
        /** blurRadius: the blur radius of the blur filter added to the image */
        blurRadius?: double,
        /** React Native's. */
        borderBottomLeftRadius?: double,
        /** React Native's. */
        borderBottomRightRadius?: double,
        /** React Native's. */
        borderRadius?: double,
        /** React Native's. */
        borderTopLeftRadius?: double,
        /** React Native's. */
        borderTopRightRadius?: double,
        /**
         * When the image is resized, the corners of the size specified by capInsets will stay a fixed size, but the
         * center content and borders of the image will be stretched.
         */
        capInsets?: any,
        /** Adds the CORS related header to the request. */
        crossOrigin?: "anonymous" | "use-credentials",
        /** A static image to display while downloading the final image off the network. */
        defaultSource?: any,
        /** Duration of fade in animation in ms. */
        fadeDuration?: int,
        /** Height of the image component. */
        height?: double,
        /**
         * similarly to `source`, this property represents the resource used to render the loading indicator for the
         * image, displayed until image is ready to be displayed, typically after when it got downloaded from network.
         */
        loadingIndicatorSource?: any,
        /** Invoked on load error with {nativeEvent: {error}} */
        onError?: Events.ImageErrorHandler,
        /** Invoked when load completes successfully { source: { uri, height, width } }. */
        onLoad?: Events.ImageLoadHandler,
        /** Invoked when load either succeeds or fails */
        onLoadEnd?: Events.Handler,
        /** Invoked on load start */
        onLoadStart?: Events.Handler,
        /** Invoked when a partial load of the image is complete. */
        onPartialLoad?: Events.Handler,
        /** Invoked on download progress with {nativeEvent: {loaded, total}} */
        onProgress?: any,
        /** React Native's. */
        progressiveRenderingEnabled?: bool,
        /** A string indicating which referrer to use when fetching the resource. */
        referrerPolicy?: "no-referrer" | "no-referrer-when-downgrade" | "origin" | "origin-when-cross-origin"
            | "same-origin" | "strict-origin" | "strict-origin-when-cross-origin" | "unsafe-url",
        /**
         * The mechanism that should be used to resize the image when the image's dimensions differ from the image
         * view's dimensions.
         */
        resizeMethod?: "none" | "auto" | "resize" | "scale",
        /** Similar to srcset from HTML. */
        srcSet?: string,
        /** Width of the image component. */
        width?: double,

        /** One of the game's icons by its name, in place of a source. */
        icon?: string,
        /** What its source is, when its name does not say: "png", "svg"... */
        imageType?: string,
    };

    /**
     * A picture: `source` a texture's path, or a sprite of a sprite sheet ("ui/hud::panel"), or `icon` an icon of the
     * atlas (tinted with `tintColor`). `resizeMode` fits a texture to the box: "stretch" (the
     * default), "cover", "contain" or "center". `imageType` draws a sprite with borders as Unity's Image Type does:
     * "sliced" (the default: corners kept, edges and middle stretched), "tiled" (edges and middle repeated) or "simple"
     * (whole, its borders ignored).
     *
     * @example
     * <Image source="ui/hud::panel" style={{ width: 64, height: 64 }} />
     */
    public function Image({
        key = "", style = null, className = "", cls = "", source = null, src = "", icon = "", tintColor = "", resizeMode = "", imageType = "",
        onLayout = null,
    }: ImageProps): Tag
    {
        const made = Box("image", key, cls, classed(style, className), null, null, null);
        // A path, or React Native's `{ uri }`
        const from = source is string path ? path : source != null ? "" + (source.uri ?? "") : src;
        if (from.length > 0) { made.prop("source", from); }
        if (resizeMode.length > 0) { made.prop("resizeMode", resizeMode); }
        if (imageType.length > 0) { made.prop("imageType", imageType); }
        if (icon.length > 0) { made.prop("icon", icon); }
        if (tintColor.length > 0) { made.prop("tintColor", tintColor); }
        if (onLayout != null) { made.prop("onLayout", onLayout); }
        return made;
    }

    /** What an Svg takes besides its shapes. */
    public type SvgProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /**
         * Tailwind classes: `"flex-1 items-center bg-slate-900 p-4"`, with `dark:`, `md:`, `landscape:`, `ios:`... (and
         * `hover:` `active:` `focus:` `disabled:` on what is pressed). `style` wins over them.
         */
        className?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /** The units its shapes are in: "0 0 24 24" by default. */
        viewBox?: string,
    };

    /**
     * Vector art, drawn by Frame (sharp at any size): `shapes` a list of paths `{ d: "M4 12H20" }`, circles `{ circle:
     * [cx, cy, r] }` and rounded rectangles `{ rect: [x, y, width, height, radius] }`, each with `fill`, `stroke` and
     * `strokeWidth` ("currentColor" is the text colour; no fill is "none"), `linecap` / `linejoin` ("round"...), in
     * `viewBox`'s units. Its size is its style's, the viewBox's when none.
     *
     * @param shapes The paths, circles and rectangles.
     * @example
     * <Svg shapes={[{ d: "M4 12H20", stroke: "currentColor", strokeWidth: 2 }]} />
     */
    public function Svg(shapes, { key = "", style = null, className = "", cls = "", viewBox = "0 0 24 24" }: SvgProps): Tag
    {
        const made = Box("svg", key, cls, classed(style, className), null, null, null);
        made.prop("shapes", shapes).prop("viewBox", viewBox);
        return made;
    }

    /** What an InputGlyph takes besides its name. */
    public type InputGlyphProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /**
         * Tailwind classes: `"flex-1 items-center bg-slate-900 p-4"`, with `dark:`, `md:`, `landscape:`, `ios:`... (and
         * `hover:` `active:` `focus:` `disabled:` on what is pressed). `style` wins over them.
         */
        className?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /** Its look, of Frame's prompt styles. */
        variant?: string,
        /** The keyboard layout the key is shown for. */
        layout?: string,
        /** The gamepad's face buttons shown: "xbox", "playstation", "nintendo". */
        face?: string,
        /** The colour of its edge. */
        edge?: string,
        /** The colour of its letters. */
        labelColor?: string,
        /** The colour it lights up with when pressed. */
        accent?: string,
        /** Its size in pixels (32). */
        size?: float,
        /** Once pressed it stays done (ticked) until `resetKey` changes. */
        latch?: bool,
        /** Sets done outright (true or false); null leaves it to the key. */
        active?,
        /** Changing it makes a latched glyph undone again. */
        resetKey?: int,
        /** Its key or button was pressed. */
        onPressed?: Events.Handler,
    };

    /**
     * An input prompt, Frame's own (React.Prompts wraps it): a key, a mouse button or a gamepad button by the name the
     * UI gives it ("E", "Space", "MouseLeft", "GamepadA", "GamepadDpadUp"...), drawn pressed while it is held. `latch`:
     * once pressed it stays done (ticked) until `resetKey` changes; `active` sets done outright; `onPressed` hears it
     * pressed.
     *
     * @param name The key or button: "E", "Space", "MouseLeft", "GamepadA".
     */
    public function InputGlyph(name: string, {
        key = "", style = null, className = "", cls = "", variant = "", layout = "", face = "", edge = "", labelColor = "", accent = "",
        size = 32.0f, latch = false, active = null, resetKey = 0, onPressed = null,
    }: InputGlyphProps): Tag
    {
        const made = Box("inputglyph", key, cls, classed(style, className), null, null, null);
        made.prop("name", name).prop("size", size);
        if (variant.length > 0) { made.prop("variant", variant); }
        if (layout.length > 0) { made.prop("layout", layout); }
        if (face.length > 0) { made.prop("face", face); }
        if (edge.length > 0) { made.prop("edge", edge); }
        if (labelColor.length > 0) { made.prop("labelColor", labelColor); }
        if (accent.length > 0) { made.prop("accent", accent); }
        if (latch) { made.prop("latch", true); }
        if (active != null) { made.prop("active", active == true); }
        if (resetKey != 0) { made.prop("resetKey", resetKey); }
        if (onPressed != null) { made.prop("onPressed", onPressed); }
        return made;
    }

    /** What a Picker takes besides its items. */
    public type PickerProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /**
         * Tailwind classes: `"flex-1 items-center bg-slate-900 p-4"`, with `dark:`, `md:`, `landscape:`, `ios:`... (and
         * `hover:` `active:` `focus:` `disabled:` on what is pressed). `style` wins over them.
         */
        className?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /** The index of the item shown. */
        selectedIndex?: int,
        /** An item chosen: its index. */
        onValueChange?: Events.IntHandler,
    };

    /**
     * One of several (Frame's dropdown): `onValueChange` hears the index chosen.
     *
     * @param items What may be chosen.
     */
    public function Picker(items: List<string>, {
        key = "", style = null, className = "", cls = "", selectedIndex = 0, onValueChange = null,
    }: PickerProps): Tag
    {
        const made = Box("picker", key, cls, classed(style, className), null, null, null);
        made.prop("items", string.join("\n", items)).prop("selectedIndex", selectedIndex);
        if (onValueChange != null) { made.prop("onValueChange", onValueChange); }
        return made;
    }

    /** What a LinearGradient takes besides its colours. */
    public type LinearGradientProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /**
         * Tailwind classes: `"flex-1 items-center bg-slate-900 p-4"`, with `dark:`, `md:`, `landscape:`, `ios:`... (and
         * `hover:` `active:` `focus:` `disabled:` on what is pressed). `style` wins over them.
         */
        className?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /** Where it starts, `{ x, y }` from 0 to 1 (the top). */
        start?,
        /** Where it ends: `{ x: 1, y: 0 }` runs it left to right; the bottom by default. */
        end?,
        /** Whether it takes the pointer: `"none"` lets it through to what is under it (a gradient laid behind a button). */
        pointerEvents?: "box-none" | "none" | "box-only" | "auto" | "",
        /** What is inside it. */
        children?: any[],
    };

    /**
     * A gradient behind its children: `colors` two colours, top to bottom, or left to right when
     * `end` is { x: 1, y: 0 }.
     *
     * @param colors The colours: the first and the last are used.
     */
    public function LinearGradient(colors, {
        key = "", style = null, className = "", cls = "", start = null, end = null, pointerEvents = "",
        children = null,
    }: LinearGradientProps): Tag
    {
        const made = Box("lineargradient", key, cls, classed(style, className), null, null, null);
        made.prop("from", "" + colors[0]).prop("to", "" + colors[colors.length - 1]);
        const across = end != null && end.x > end.y;
        made.prop("vertical", !across);
        if (pointerEvents.length > 0) { made.prop("pointerEvents", pointerEvents); }
        made.children = Element.kids(children);
        return made;
    }

    /** What Particles take besides the preset. */
    public type ParticlesProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /**
         * Tailwind classes: `"flex-1 items-center bg-slate-900 p-4"`, with `dark:`, `md:`, `landscape:`, `ios:`... (and
         * `hover:` `active:` `focus:` `disabled:` on what is pressed). `style` wins over them.
         */
        className?: string,
        /** Classes of the UI's stylesheet (styles.json), space separated, with their `:hover` and `:pressed` looks. */
        cls?: string,
        /** So many at once as it appears, and again whenever it changes; 0 (the default) is a steady stream. */
        burst?: int,
    };

    /**
     * Particles in one of Frame's looks (`preset`: "confetti", "burst", "sparkle", "dust", "snow", "embers", "magic",
     * "bubbles", "sparks", "fire") in its box (give it a size; they may fly out of it): a steady stream, or with
     * `burst` so many at once as it appears (and again whenever `burst` changes).
     *
     * @param preset The look: "confetti", "burst", "sparkle", "dust", "snow", "embers", "magic", "bubbles", "sparks",
     * "fire".
     */
    public function Particles(preset: string, { key = "", style = null, className = "", cls = "", burst = 0 }: ParticlesProps): Tag
    {
        const made = Box("particles", key, cls, classed(style, className), null, null, null);
        made.prop("preset", preset);
        if (burst > 0) { made.prop("burst", burst); }
        return made;
    }
}
