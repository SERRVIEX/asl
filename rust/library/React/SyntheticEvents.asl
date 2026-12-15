module React
{
    import { Platform } from System;

    // React Native's events, with its names and its fields (react-native 0.81's types): what a handler is given.
    // `import { GestureResponderEvent, LayoutChangeEvent } from React.Native;` (or from React). A handler may take fewer
    // parameters than it is passed, as in TypeScript: `onPress={() => go()}` and `onPress={e => go(e.nativeEvent.pageX)}`.

    /**
     * An event as React Native gives it: what the native side said (`nativeEvent`), what it happened to, and
     * `preventDefault`/`stopPropagation`.
     *
     * @example
     * <Pressable onPress={e => moveTo(e.nativeEvent.locationX, e.nativeEvent.locationY)} />
     */
    public class NativeSyntheticEvent<T>
    {
        /** Whether it goes on to what it is in. */
        public bubbles: bool = false;
        /** Whether `preventDefault` means anything for it. */
        public cancelable: bool = true;
        /** The element whose handler runs (its host id). */
        public currentTarget: int = 0;
        /** Whether `preventDefault` was called. */
        public defaultPrevented: bool = false;
        /** 2: at its target. */
        public eventPhase: int = 2;
        /** Made by the host, not by a script. */
        public isTrusted: bool = true;
        /** What the native side said. */
        public nativeEvent: T;
        /** The element it happened to (its host id). */
        public target: int = 0;
        /** When, in milliseconds since 1970. */
        public timeStamp: double = 0;
        /** What happened: "press", "layout", "scroll"... */
        public type: string = "";

        private stopped = false;

        /**
         * An event the host made.
         *
         * @param type What happened: "press".
         * @param target The element (its host id).
         * @param nativeEvent What the native side said.
         */
        public NativeSyntheticEvent(type: string, target: int, nativeEvent: T)
        {
            self.type = type;
            self.target = target;
            self.currentTarget = target;
            self.nativeEvent = nativeEvent;
            self.timeStamp = (double)Platform.unixMilliseconds();
        }

        /** Asks that what would follow it does not (a back that a dialog took goes no further). */
        public function preventDefault(): void { self.defaultPrevented = true; }

        /** Stops it going on to what it is in. */
        public function stopPropagation(): void { self.stopped = true; }

        /** React's, from before events were pooled: nothing to do. */
        public function persist(): void { }

        /** Whether `preventDefault` was called. */
        public function isDefaultPrevented(): bool { return self.defaultPrevented; }

        /** Whether `stopPropagation` was called. */
        public function isPropagationStopped(): bool { return self.stopped; }
    }

    /** A touch, or the press of a pointer: where, in the element (`locationX`) and on the screen (`pageX`). */
    public type NativeTouchEvent = {
        /** The touches that changed in this event. */
        changedTouches: NativeTouchEvent[],
        /** How hard (3D touch); 0 where it cannot be told. */
        force?: double,
        /** Which touch. */
        identifier: string,
        /** Where in the element, from its left. */
        locationX: double,
        /** Where in the element, from its top. */
        locationY: double,
        /** Where on the screen, from its left. */
        pageX: double,
        /** Where on the screen, from its top. */
        pageY: double,
        /** The element touched. */
        target: string,
        /** When, in milliseconds. */
        timestamp: double,
        /** Every touch on the screen now. */
        touches: NativeTouchEvent[],
    };

    /** A press, a touch, a responder's move: `e.nativeEvent.locationX`. */
    public type GestureResponderEvent = NativeSyntheticEvent<NativeTouchEvent>;

    /** A mouse over an element (Pressable's `onHoverIn`/`onHoverOut`). */
    public type NativeMouseEvent = {
        altKey: bool, button: int, buttons: int, clientX: double, clientY: double, ctrlKey: bool, detail: int,
        metaKey: bool, offsetX: double, offsetY: double, pageX: double, pageY: double, relatedTarget: int,
        screenX: double, screenY: double, shiftKey: bool, x: double, y: double,
    };

    /** The pointer over an element: `e.nativeEvent.offsetX`. */
    public type MouseEvent = NativeSyntheticEvent<NativeMouseEvent>;

    /** A pointer (mouse, touch, pen): the web's PointerEvent. */
    public type NativePointerEvent = {
        altKey: bool, button: int, buttons: int, clientX: double, clientY: double, ctrlKey: bool, detail: int,
        height: double, isPrimary: bool, metaKey: bool, offsetX: double, offsetY: double, pageX: double, pageY: double,
        pointerId: int, pointerType: string, pressure: double, relatedTarget: int, screenX: double, screenY: double,
        shiftKey: bool, tangentialPressure: double, tiltX: double, tiltY: double, twist: double, width: double,
        x: double, y: double,
    };

    /** `onPointerDown`, `onPointerMove`...: `e.nativeEvent.offsetX`, `e.nativeEvent.pointerType`. */
    public type PointerEvent = NativeSyntheticEvent<NativePointerEvent>;

    /** Where layout put an element: in its parent. */
    public type LayoutRectangle = { x: double, y: double, width: double, height: double };

    /** What `onLayout` is told. */
    public type LayoutChangeEventData = { layout: LayoutRectangle };

    /** `onLayout`: `e.nativeEvent.layout.width`. */
    public type LayoutChangeEvent = NativeSyntheticEvent<LayoutChangeEventData>;

    /** A point of a scroll view. */
    public type NativeScrollPoint = { x: double, y: double };

    /** A size of a scroll view. */
    public type NativeScrollSize = { width: double, height: double };

    /** The insets of a scroll view's content. */
    public type NativeScrollRectangle = { top: double, left: double, bottom: double, right: double };

    /** How fast a scroll view moves. */
    public type NativeScrollVelocity = { x: double, y: double };

    /** Where a scroll view is: `contentOffset.y`, how big what it holds is, how big it is. */
    public type NativeScrollEvent = {
        contentInset: NativeScrollRectangle,
        contentOffset: NativeScrollPoint,
        contentSize: NativeScrollSize,
        layoutMeasurement: NativeScrollSize,
        targetContentOffset?: NativeScrollPoint,
        velocity?: NativeScrollVelocity,
        zoomScale: double,
    };

    /** `onScroll`, `onScrollBeginDrag`...: `e.nativeEvent.contentOffset.y`. */
    public type ScrollEvent = NativeSyntheticEvent<NativeScrollEvent>;

    /** What an element's focus event names. */
    public type TargetedEvent = { target: int };

    /** `onFocus`. */
    public type FocusEvent = NativeSyntheticEvent<TargetedEvent>;

    /** `onBlur`. */
    public type BlurEvent = NativeSyntheticEvent<TargetedEvent>;

    /** A TextInput's text changed. */
    public type TextInputChangeEventData = { eventCount: int, target: int, text: string };

    /** TextInput's `onChange`: `e.nativeEvent.text`. */
    public type TextInputChangeEvent = NativeSyntheticEvent<TextInputChangeEventData>;

    /** A key typed into a TextInput: "a", "Enter", "Backspace". */
    public type TextInputKeyPressEventData = { key: string };

    /** TextInput's `onKeyPress`: `e.nativeEvent.key`. */
    public type TextInputKeyPressEvent = NativeSyntheticEvent<TextInputKeyPressEventData>;

    /** Where a TextInput's selection is. */
    public type TextInputSelectionChangeEventData = { selection: { start: int, end: int }, target: int };

    /** TextInput's `onSelectionChange`. */
    public type TextInputSelectionChangeEvent = NativeSyntheticEvent<TextInputSelectionChangeEventData>;

    /** A TextInput's focus, with its text. */
    public type TextInputFocusEventData = { eventCount: int, target: int, text: string };

    /** A TextInput's focus (React Native 0.81 gives TextInput's `onFocus` a FocusEvent). */
    public type TextInputFocusEvent = NativeSyntheticEvent<TextInputFocusEventData>;

    /** A TextInput's text when editing ends. */
    public type TextInputEndEditingEventData = { text: string };

    /** TextInput's `onEndEditing`. */
    public type TextInputEndEditingEvent = NativeSyntheticEvent<TextInputEndEditingEventData>;

    /** A TextInput's text when it is submitted. */
    public type TextInputSubmitEditingEventData = { text: string };

    /** TextInput's `onSubmitEditing`: `e.nativeEvent.text`. */
    public type TextInputSubmitEditingEvent = NativeSyntheticEvent<TextInputSubmitEditingEventData>;

    /** How big a multiline TextInput's text is. */
    public type TextInputContentSizeChangeEventData = { contentSize: { width: double, height: double } };

    /** TextInput's `onContentSizeChange`. */
    public type TextInputContentSizeChangeEvent = NativeSyntheticEvent<TextInputContentSizeChangeEventData>;

    /** Where a TextInput's text is scrolled. */
    public type TextInputScrollEventData = { contentOffset: { x: double, y: double } };

    /** TextInput's `onScroll`. */
    public type TextInputScrollEvent = NativeSyntheticEvent<TextInputScrollEventData>;

    /** A Switch turned. */
    public type SwitchChangeEventData = { target: int, value: bool };

    /** Switch's `onChange`: `e.nativeEvent.value`. */
    public type SwitchChangeEvent = NativeSyntheticEvent<SwitchChangeEventData>;

    /** An image that loaded: its size and where it came from. */
    public type ImageLoadEventData = { source: { width: double, height: double, uri: string } };

    /** Image's `onLoad`. */
    public type ImageLoadEvent = NativeSyntheticEvent<ImageLoadEventData>;

    /** Why an image did not load. */
    public type ImageErrorEventData = { error: any };

    /** Image's `onError`. */
    public type ImageErrorEvent = NativeSyntheticEvent<ImageErrorEventData>;

    /** One line of laid out text. */
    public type TextLayoutLine = { ascender: double, capHeight: double, descender: double, height: double, text: string, width: double, x: double, xHeight: double, y: double };

    /** How a Text was laid out, line by line. */
    public type TextLayoutEventData = { lines: TextLayoutLine[], target: int };

    /** Text's `onTextLayout`. */
    public type TextLayoutEvent = NativeSyntheticEvent<TextLayoutEventData>;

    /** An accessibility action's name ("activate", "increment"...). */
    public type AccessibilityActionEventData = { actionName: string };

    /** `onAccessibilityAction`. */
    public type AccessibilityActionEvent = NativeSyntheticEvent<AccessibilityActionEventData>;

    /** How far past its edges a press still reaches (`hitSlop`), or keeps pressing (`pressRetentionOffset`). */
    public type Insets = { top?: double, left?: double, bottom?: double, right?: double };

    /** What Pressable's `style` and `children` functions are told. */
    public type PressableStateCallbackType = { pressed: bool, hovered?: bool, focused?: bool };

    /** An accessibility action an element offers: `{ name: "activate", label: "Open" }`. */
    public type AccessibilityActionInfo = { name: string, label?: string };

    /** What an element is to a screen reader, now: `{ disabled: true, selected: false }`. */
    public type AccessibilityState = { disabled?: bool, selected?: bool, checked?: any, busy?: bool, expanded?: bool };

    /** A value a screen reader reads out: `{ min: 0, max: 100, now: 40 }` or `{ text: "40%" }`. */
    public type AccessibilityValue = { min?: double, max?: double, now?: double, text?: string };
}
