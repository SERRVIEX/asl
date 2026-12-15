module React
{
    import { Platform } from System;

    /**
     * What a handler is: a function in a tag's props, called as it is when the host reports the event
     * (no tokens, no tables - the host names the element and the event, the element's current handler
     * runs).
     */
    public static class Events
    {
        /** A handler of nothing: `onPress`. */
        public type Handler = () => void;

        /** A handler of what the host said: `onDrag(e)`, `onKeyDown(e)`. */
        public type HandlerOf = (argument: any) => void;

        /** Hears text: `onChangeText(text)`. */
        public type TextHandler = (text: string) => void;

        /** Hears on or off: `onValueChange(value)`. */
        public type BoolHandler = (value: bool) => void;

        /** Hears a number: a Slider's `onValueChange(value)`. */
        public type FloatHandler = (value: float) => void;

        /** Hears an index: `onPressItem(index)`. */
        public type IntHandler = (index: int) => void;

        /** Hears a number: a NumberField's `onValueChange(value)`. */
        public type NumberHandler = (value: double) => void;

        /** Hears one number of several: `onValueChange(index, value)`. */
        public type VectorHandler = (index: int, value: double) => void;

        /**
         * Whether a prop's value is a handler (what the host is told to listen for).
         *
         * @param value A prop's value.
         * @returns Whether it is a function.
         */
        public static function isHandler(value): bool
        {
            return value is Handler || value is HandlerOf || value is TextHandler || value is BoolHandler
                || value is FloatHandler || value is IntHandler || value is NumberHandler || value is VectorHandler
                || value is GestureHandler || value is GestureQuestion || value is PointerHandler || value is MouseHandler
                || value is LayoutHandler || value is ScrollHandler || value is FocusHandler || value is TextInputChangeHandler
                || value is TextInputKeyPressHandler || value is TextInputSelectionChangeHandler || value is TextInputEndEditingHandler
                || value is TextInputSubmitEditingHandler || value is TextInputContentSizeChangeHandler || value is TextInputScrollHandler
                || value is SwitchChangeHandler || value is ImageLoadHandler || value is ImageErrorHandler || value is TextLayoutHandler
                || value is AccessibilityActionHandler || value is NativeHandler;
        }

        /**
         * The prop that holds an event's handler: "click" is `onClick`, "dragstart" `onDragStart`; a prop's
         * name (`onPress`) is itself.
         *
         * @param eventName The event: "click".
         * @returns Its prop: "onClick".
         */
        public static function propOf(eventName: string): string
        {
            if (eventName.length > 2 && eventName.startsWith("on") && eventName.substring(2, 1).toLower() != eventName.substring(2, 1)) { return eventName; }
            if (eventName == "dragstart") { return "onDragStart"; }
            if (eventName == "dragend") { return "onDragEnd"; }
            return "on" + eventName.substring(0, 1).toUpper() + eventName.substring(1, eventName.length - 1);
        }

        /**
         * The event a prop is the handler of, or "" when it is not one.
         *
         * @param propName A prop: "onClick".
         * @returns Its event: "click".
         */
        public static function eventOf(propName: string): string
        {
            if (propName.length < 3 || !propName.startsWith("on")) { return ""; }
            const rest = propName.substring(2, propName.length - 2);
            if (rest.length == 0 || rest.substring(0, 1).toLower() == rest.substring(0, 1)) { return ""; }
            return rest.toLower();
        }

        /**
         * Calls a handler with what the host said about the event.
         *
         * @param handler The handler.
         * @param argument What the host said.
         * @returns Whether it was called.
         */
        public static function invoke(handler, argument): bool
        {
            if (handler is Handler plain) { plain(); return true; }
            if (handler is HandlerOf taking) { taking(argument); return true; }
            if (handler is TextHandler text) { text(argument.text ?? ""); return true; }
            if (handler is BoolHandler flag) { flag(argument.value == true); return true; }
            if (handler is FloatHandler number) { number(argument.value); return true; }
            if (handler is IntHandler index) { index(argument.index); return true; }
            if (handler is NumberHandler real) { real(argument.value); return true; }
            if (handler is VectorHandler part) { part(argument.index, argument.value); return true; }
            return false;
        }

        /** A press, a touch: `(e: GestureResponderEvent) => void`. */
        public type GestureHandler = (event: GestureResponderEvent) => void;
        /** A responder's question (`onStartShouldSetResponder`): whether this element takes the touch. */
        public type GestureQuestion = (event: GestureResponderEvent) => bool;
        /** The mouse over it. */
        public type MouseHandler = (event: MouseEvent) => void;
        /** A pointer: down, move, up, enter, leave, cancel. */
        public type PointerHandler = (event: PointerEvent) => void;
        /** Where layout put it. */
        public type LayoutHandler = (event: LayoutChangeEvent) => void;
        /** Where a scroll view is. */
        public type ScrollHandler = (event: ScrollEvent) => void;
        /** The focus came or went. */
        public type FocusHandler = (event: FocusEvent) => void;
        /** A TextInput's text changed. */
        public type TextInputChangeHandler = (event: TextInputChangeEvent) => void;
        /** A key typed into a TextInput. */
        public type TextInputKeyPressHandler = (event: TextInputKeyPressEvent) => void;
        /** A TextInput's selection moved. */
        public type TextInputSelectionChangeHandler = (event: TextInputSelectionChangeEvent) => void;
        /** A TextInput's editing ended. */
        public type TextInputEndEditingHandler = (event: TextInputEndEditingEvent) => void;
        /** A TextInput was submitted. */
        public type TextInputSubmitEditingHandler = (event: TextInputSubmitEditingEvent) => void;
        /** A multiline TextInput's text grew or shrank. */
        public type TextInputContentSizeChangeHandler = (event: TextInputContentSizeChangeEvent) => void;
        /** A TextInput's text scrolled. */
        public type TextInputScrollHandler = (event: TextInputScrollEvent) => void;
        /** A Switch turned. */
        public type SwitchChangeHandler = (event: SwitchChangeEvent) => void;
        /** An image loaded. */
        public type ImageLoadHandler = (event: ImageLoadEvent) => void;
        /** An image did not load. */
        public type ImageErrorHandler = (event: ImageErrorEvent) => void;
        /** A Text's lines. */
        public type TextLayoutHandler = (event: TextLayoutEvent) => void;
        /** An accessibility action. */
        public type AccessibilityActionHandler = (event: AccessibilityActionEvent) => void;
        /** Any other native event (Modal's `onRequestClose`, `onShow`). */
        public type NativeHandler = (event: NativeSyntheticEvent<any>) => void;

        /**
         * Calls a handler with the event its type asks for, made from what the host said: a React Native event
         * (`GestureResponderEvent`, `LayoutChangeEvent`...) for a handler of one, what the host said as it is for an
         * `Events.HandlerOf`, the text or the value for the others.
         *
         * @param handler The handler.
         * @param prop The prop it is: "onPress".
         * @param target The element (its host id).
         * @param said What the host said.
         * @returns Whether it was called.
         */
        public static function deliver(handler, prop: string, target: int, said): bool
        {
            if (handler == null) { return false; }
            if (Events.invoke(handler, said)) { return true; }
            const type = Events.eventOf(prop);
            if (handler is GestureHandler gesture) { gesture(new NativeSyntheticEvent<NativeTouchEvent>(type, target, Events.touch(said))); return true; }
            if (handler is PointerHandler pointer) { pointer(new NativeSyntheticEvent<NativePointerEvent>(type, target, Events.pointer(said))); return true; }
            if (handler is MouseHandler mouse) { mouse(new NativeSyntheticEvent<NativeMouseEvent>(type, target, Events.mouse(said))); return true; }
            if (handler is LayoutHandler layout) { layout(new NativeSyntheticEvent<LayoutChangeEventData>(type, target, Events.laidOut(said))); return true; }
            if (handler is ScrollHandler scroll) { scroll(new NativeSyntheticEvent<NativeScrollEvent>(type, target, Events.scrolled(said))); return true; }
            if (handler is FocusHandler focus) { focus(new NativeSyntheticEvent<TargetedEvent>(type, target, { target: target })); return true; }
            if (handler is TextInputChangeHandler change) { change(new NativeSyntheticEvent<TextInputChangeEventData>(type, target, { eventCount: 1, target: target, text: Events.text(said) })); return true; }
            if (handler is TextInputSubmitEditingHandler submit) { submit(new NativeSyntheticEvent<TextInputSubmitEditingEventData>(type, target, { text: Events.text(said) })); return true; }
            if (handler is TextInputEndEditingHandler ended) { ended(new NativeSyntheticEvent<TextInputEndEditingEventData>(type, target, { text: Events.text(said) })); return true; }
            if (handler is TextInputKeyPressHandler key) { key(new NativeSyntheticEvent<TextInputKeyPressEventData>(type, target, { key: said?.key ?? "" })); return true; }
            if (handler is SwitchChangeHandler turned) { turned(new NativeSyntheticEvent<SwitchChangeEventData>(type, target, { target: target, value: said?.value == true })); return true; }
            if (handler is ImageLoadHandler loaded) { loaded(new NativeSyntheticEvent<ImageLoadEventData>(type, target, { source: { width: Events.number(said?.width), height: Events.number(said?.height), uri: said?.uri ?? "" } })); return true; }
            if (handler is ImageErrorHandler failed) { failed(new NativeSyntheticEvent<ImageErrorEventData>(type, target, { error: said?.error })); return true; }
            if (handler is AccessibilityActionHandler action) { action(new NativeSyntheticEvent<AccessibilityActionEventData>(type, target, { actionName: said?.actionName ?? "" })); return true; }
            if (handler is NativeHandler other) { other(new NativeSyntheticEvent<any>(type, target, said)); return true; }
            return false;
        }

        /**
         * Asks a responder's question (`onStartShouldSetResponder`, `onMoveShouldSetResponder`,
         * `onResponderTerminationRequest`) and gives its answer: false when there is no handler or it answers nothing.
         *
         * @param handler The handler.
         * @param prop The prop it is.
         * @param target The element (its host id).
         * @param said What the host said.
         * @returns Its answer.
         */
        public static function ask(handler, prop: string, target: int, said): bool
        {
            if (handler is GestureQuestion question) { return question(new NativeSyntheticEvent<NativeTouchEvent>(Events.eventOf(prop), target, Events.touch(said))) == true; }
            return false;
        }

        // What the host said, as React Native's events are: the host says `{ x, y, localX, localY, button }` (the
        // screen and the element), React Native `pageX` and `locationX`
        private static function number(value): double { return value == null ? 0.0 : value; }

        private static function text(said): string { return said?.text ?? ""; }

        // When, in milliseconds: the host says seconds
        private static function when(said): double
        {
            return said?.timestamp == null ? (double)Platform.unixMilliseconds() : Events.number(said.timestamp) * 1000.0;
        }

        private static function touch(said): NativeTouchEvent
        {
            const at: NativeTouchEvent = {
                changedTouches: [], identifier: "0", locationX: Events.number(said?.localX), locationY: Events.number(said?.localY),
                pageX: Events.number(said?.x), pageY: Events.number(said?.y), target: "", timestamp: Events.when(said), touches: [],
            };
            return at;
        }

        private static function pointer(said): NativePointerEvent
        {
            const x = Events.number(said?.x), y = Events.number(said?.y), localX = Events.number(said?.localX), localY = Events.number(said?.localY);
            const button: int = said?.button ?? 0;
            const buttons: int = said?.buttons ?? 0;
            const at: NativePointerEvent = {
                altKey: said?.altKey == true, button: button, buttons: buttons, clientX: x, clientY: y, ctrlKey: said?.ctrlKey == true, detail: 0,
                height: 1.0, isPrimary: true, metaKey: said?.metaKey == true, offsetX: localX, offsetY: localY, pageX: x, pageY: y, pointerId: 1,
                pointerType: "mouse", pressure: buttons == 0 ? 0.0 : 0.5, relatedTarget: 0, screenX: x, screenY: y, shiftKey: said?.shiftKey == true,
                tangentialPressure: 0.0, tiltX: 0.0, tiltY: 0.0, twist: 0.0, width: 1.0, x: x, y: y,
            };
            return at;
        }

        private static function mouse(said): NativeMouseEvent
        {
            const x = Events.number(said?.x), y = Events.number(said?.y), localX = Events.number(said?.localX), localY = Events.number(said?.localY);
            const button: int = said?.button ?? 0;
            const buttons: int = said?.buttons ?? 0;
            const at: NativeMouseEvent = {
                altKey: said?.altKey == true, button: button, buttons: buttons, clientX: x, clientY: y, ctrlKey: said?.ctrlKey == true, detail: 0,
                metaKey: said?.metaKey == true, offsetX: localX, offsetY: localY, pageX: x, pageY: y, relatedTarget: 0, screenX: x, screenY: y,
                shiftKey: said?.shiftKey == true, x: x, y: y,
            };
            return at;
        }

        private static function laidOut(said): LayoutChangeEventData
        {
            const box = said?.layout;
            const at: LayoutChangeEventData = {
                layout: { x: Events.number(box?.x), y: Events.number(box?.y), width: Events.number(box?.width), height: Events.number(box?.height) },
            };
            return at;
        }

        private static function scrolled(said): NativeScrollEvent
        {
            const at: NativeScrollEvent = {
                contentInset: { top: 0.0, left: 0.0, bottom: 0.0, right: 0.0 },
                contentOffset: { x: Events.number(said?.contentOffset?.x), y: Events.number(said?.contentOffset?.y) },
                contentSize: { width: Events.number(said?.contentSize?.width), height: Events.number(said?.contentSize?.height) },
                layoutMeasurement: { width: Events.number(said?.layoutMeasurement?.width), height: Events.number(said?.layoutMeasurement?.height) },
                zoomScale: 1.0,
            };
            return at;
        }
    }
}
