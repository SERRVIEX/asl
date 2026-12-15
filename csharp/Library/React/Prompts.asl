// Input prompts, every game's: a keyboard key, a mouse button or a gamepad button, drawn by Frame's InputGlyph (vectors,
// labels in the UI's font) and following the input — drawn pressed while held, done (ticked) once pressed with `latch`.
//
//     <KeyCap name="E" />                          // letters, digits, "Space", "Tab", "Shift", "Enter", "Backspace", "Escape",
//                                                  // "Ctrl", "Alt", "CapsLock", "Delete", "PageUp", "F1"..., "ArrowUp"...,
//                                                  // "Mouse", "MouseLeft", "MouseRight", "MouseMiddle", "MouseWheelUp",
//                                                  // "MouseWheelDown", "Mouse4", "Mouse5"
//     <KeyCap name="Space" variant="light" size={28.0f} />  // "dark" (the default), "light", "outline"; or face, edge, labelColor
//     <PadButton name="A" />                       // "A" "B" "X" "Y", "LB" "RB" "LT" "RT", "Dpad", "DpadUp"..., "LeftStick",
//                                                  // "RightStick", "LeftStickUp"..., "L3" "R3", "View" "Menu", "Home",
//                                                  // "Share", "Touchpad", "P1".."P4" (back paddles)
//     <PadButton name="A" variant="color" layout="playstation" />  // "dark", "light", "outline", "color"; "xbox",
//                                                  // "playstation" (✕ ○ □ △), "nintendo" — by default the connected pad's
//     <InputPrompt name="GamepadA" />              // a key as the UI names it (onKeyDown, useKey): a gamepad's or a keyboard's
//     <Prompt keyboard="E" gamepad="GamepadX" />   // the one for what the person is using now
//     <KeyCap name="W" latch={true} onPressed={...} />  // a tutorial's step: ticked once W is pressed, until resetKey changes
//
// The positions are an Xbox pad's (Godot names them so): A the bottom button, B the right, X the left, Y the top — a
// PlayStation pad's ✕ ○ □ △ and a Nintendo pad's B A Y X in the same places.
module React.Prompts
{
    import { Tag, Events } from React;
    import { InputGlyph } from React.Native;
    import { useInputDevice } from React.Input;

    /** What a KeyCap takes besides its name. */
    public type KeyCapProps = {
        /** Its size in pixels (32). */
        size?: float,
        /** Its look: "dark" (the default), "light" or "outline". */
        variant?: string,
        /** The colour of its top. */
        face?: string,
        /** The colour of its edge. */
        edge?: string,
        /** The colour of its letters. */
        labelColor?: string,
        /** The colour it lights up with when pressed. */
        accent?: string,
        /** Once pressed it stays done (ticked) until `resetKey` changes: a tutorial's step. */
        latch?: bool,
        /** Done (true) or not (false) outright; null leaves it to the key. */
        active?,
        /** Changing it makes a latched prompt undone again. */
        resetKey?: int,
        /** Its key or button was pressed. */
        onPressed?: Events.Handler,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
    };

    /**
     * A keyboard's key or a mouse's button.
     *
     * @param name The key: a letter, a digit, "Space", "Tab", "Shift", "Enter", "Escape", "F1", "ArrowUp", "MouseLeft",
     * "MouseWheelUp"...
     * @example
     * <KeyCap name="E" />
     */
    public function KeyCap(name: string, {
        size = 32.0f, variant = "", face = "", edge = "", labelColor = "", accent = "", latch = false, active = null,
        resetKey = 0, onPressed = null, style = null,
    }: KeyCapProps): Tag
    {
        return <InputGlyph name={name} size={size} variant={variant} face={face} edge={edge} labelColor={labelColor}
                           accent={accent} latch={latch} active={active} resetKey={resetKey} onPressed={onPressed} style={style} />;
    }

    /** What a PadButton takes besides its name. */
    public type PadButtonProps = {
        /** Its size in pixels (32). */
        size?: float,
        /** Its look: "dark", "light", "outline" or "color". */
        variant?: string,
        /** Whose buttons: "xbox", "playstation" (✕ ○ □ △) or "nintendo"; by default the connected pad's. */
        layout?: string,
        /** The colour it lights up with when pressed. */
        accent?: string,
        /** Once pressed it stays done (ticked) until `resetKey` changes: a tutorial's step. */
        latch?: bool,
        /** Done (true) or not (false) outright; null leaves it to the key. */
        active?,
        /** Changing it makes a latched prompt undone again. */
        resetKey?: int,
        /** Its key or button was pressed. */
        onPressed?: Events.Handler,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
    };

    /**
     * A gamepad's button, as the connected pad shows it (or `layout`).
     *
     * @param name The button: "A" "B" "X" "Y", "LB" "RB" "LT" "RT", "DpadUp", "LeftStick", "View", "Menu"...
     * @example
     * <PadButton name="A" variant="color" />
     */
    public function PadButton(name: string, {
        size = 32.0f, variant = "", layout = "", accent = "", latch = false, active = null, resetKey = 0,
        onPressed = null, style = null,
    }: PadButtonProps): Tag
    {
        return <InputGlyph name={padName(name)} size={size} variant={variant} layout={layout} accent={accent}
                           latch={latch} active={active} resetKey={resetKey} onPressed={onPressed} style={style} />;
    }

    /** What an InputPrompt takes besides its name. */
    public type InputPromptProps = {
        /** Its size in pixels (32). */
        size?: float,
        /** Its look: "dark", "light", "outline" (and "color" for a pad's). */
        variant?: string,
        /** Once pressed it stays done (ticked) until `resetKey` changes: a tutorial's step. */
        latch?: bool,
        /** Done (true) or not (false) outright; null leaves it to the key. */
        active?,
        /** Changing it makes a latched prompt undone again. */
        resetKey?: int,
        /** Its key or button was pressed. */
        onPressed?: Events.Handler,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
    };

    /**
     * A key as the UI names it (onKeyDown, useKey): a gamepad's button, else a keyboard's key.
     *
     * @param name The key: "GamepadA", "E".
     */
    public function InputPrompt(name: string, {
        size = 32.0f, variant = "", latch = false, active = null, resetKey = 0, onPressed = null, style = null,
    }: InputPromptProps): Tag
    {
        return <InputGlyph name={name} size={size} variant={variant} latch={latch} active={active} resetKey={resetKey}
                           onPressed={onPressed} style={style} />;
    }

    /** What a Prompt takes. */
    public type PromptProps = {
        /** The key shown with a keyboard or a mouse: "E". */
        keyboard?: string,
        /** The button shown with a gamepad: "GamepadX". */
        gamepad?: string,
        /** Its size in pixels (32). */
        size?: float,
        /** Its look: "dark", "light", "outline". */
        variant?: string,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
    };

    /**
     * The prompt for what the person is using now: the gamepad's button with a pad, else the key.
     *
     * @example
     * <Prompt keyboard="E" gamepad="GamepadX" />
     */
    public function Prompt({
        keyboard = "", gamepad = "", size = 32.0f, variant = "", style = null,
    }: PromptProps): Tag
    {
        const device = useInputDevice();
        const name = device == "gamepad" && gamepad.length > 0 ? gamepad : keyboard;
        return <InputGlyph name={name} size={size} variant={variant} style={style} />;
    }

    /**
     * A pad's button by its short name, as the UI names it: "A" is "GamepadA", "View" is "GamepadBack", "Menu"
     * "GamepadStart", "Home" "GamepadGuide".
     *
     * @param name The short name: "A", "View", "DpadUp".
     * @returns The UI's: "GamepadA", "GamepadBack".
     */
    public function padName(name: string): string
    {
        if (name.startsWith("Gamepad")) { return name; }
        if (name == "View") { return "GamepadBack"; }
        if (name == "Menu") { return "GamepadStart"; }
        if (name == "Home") { return "GamepadGuide"; }
        return "Gamepad" + name;
    }
}
