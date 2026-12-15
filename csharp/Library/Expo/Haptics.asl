// Expo's expo-haptics: a tap felt. On a phone the system's own (iOS's feedback generators, Android's haptic feedback),
// a Mac's trackpad, and on a PC the gamepad's motors.
//
//     impactAsync(ImpactFeedbackStyle.Heavy);
//     notificationAsync(NotificationFeedbackType.Success);
//     selectionAsync();
module Expo.Haptics
{
    import { Bridge } from Expo;
    import { Promise } from System;

    /** How heavy an impact feels: a light tap to a heavy knock; `Rigid` sharp, `Soft` dull. */
    public enum ImpactFeedbackStyle { Light, Medium, Heavy, Rigid, Soft }

    /** How something went, felt: done, careful, failed. */
    public enum NotificationFeedbackType { Success, Warning, Error }

    /**
     * A medium impact: something landed, snapped into place, hit.
     *
     * @returns True once it is asked for.
     */
    public function impactAsync(): Promise<bool> { return impactAsync(ImpactFeedbackStyle.Medium); }

    /**
     * An impact as heavy as the style says.
     *
     * @param style How heavy it feels.
     * @returns True once it is asked for.
     * @example
     * impactAsync(ImpactFeedbackStyle.Heavy);
     */
    public function impactAsync(style: ImpactFeedbackStyle): Promise<bool> { return feel(style.toString().toLower()); }

    /**
     * A success felt: something finished well.
     *
     * @returns True once it is asked for.
     */
    public function notificationAsync(): Promise<bool> { return notificationAsync(NotificationFeedbackType.Success); }

    /**
     * How something went, felt: success, warning or error.
     *
     * @param type Which.
     * @returns True once it is asked for.
     * @example
     * notificationAsync(NotificationFeedbackType.Error);
     */
    public function notificationAsync(type: NotificationFeedbackType): Promise<bool> { return feel(type.toString().toLower()); }

    /**
     * A choice changed: a picker's wheel turning, a tab chosen.
     *
     * @returns True once it is asked for.
     */
    public function selectionAsync(): Promise<bool> { return feel("selection"); }

    /**
     * A plain buzz: a phone's motor, a PC's gamepad.
     *
     * @param milliseconds How long.
     * @param amplitude How strong, 0 to 1; -1 for the device's own strength.
     * @returns True once it is asked for.
     */
    public function vibrateAsync(milliseconds: int, amplitude: double): Promise<bool>
    {
        Bridge.send("haptics.vibrate", { milliseconds, amplitude });
        return Promise.resolve(true);
    }

    function feel(kind: string): Promise<bool>
    {
        Bridge.send("haptics.feel", { kind });
        return Promise.resolve(true);
    }
}
