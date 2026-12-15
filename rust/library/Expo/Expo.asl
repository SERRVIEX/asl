// Expo's device modules, written again in ASL: what React Native apps use for notifications, haptics, sensors, the
// camera, sound, pickers, files, tracking, location and Bluetooth, with Expo's names and shapes. Each asks the host (in a
// Godot game: DeviceKit) through the bridge below, and answers as Expo does: a promise, a subscription, a hook.
//
//     import { scheduleNotificationAsync, SchedulableTriggerInputTypes } from Expo.Notifications;
//     await scheduleNotificationAsync({ content: { title: "Crops are ready", body: "Come harvest" },
//         trigger: { type: SchedulableTriggerInputTypes.TIME_INTERVAL, seconds: 3600 } });
module Expo
{
    import { Screens } from React;
    import { List, Map } from System.Collections;
    import { Promise } from System;

    /**
     * What registering a listener gives back (Expo's EventSubscription): `remove()` stops the listener.
     *
     * @example
     * const sub = addNotificationReceivedListener(n => show(n));
     * sub.remove();
     */
    public class Subscription
    {
        private undo: () => void;

        /**
         * A subscription that runs `undo` the first time it is removed.
         *
         * @param undo What stops the listener; null for a subscription with nothing to stop.
         */
        public Subscription(undo: () => void) { self.undo = undo; }

        /** Stops the listener. Removing it again does nothing. */
        public function remove() { if (self.undo != null) { const undo = self.undo; self.undo = null; undo(); } }
    }

    /**
     * A permission's state, as every Expo module answers it.
     *
     * `status` is "granted", "denied" or "undetermined" (not asked yet). `granted` is `status == "granted"`.
     * `canAskAgain` is false once the system will not ask the person again (they must change it in the settings).
     * `expires` is "never". `ios` and `android` hold what one system says beside it (iOS's notification settings, Android's
     * location accuracy).
     */
    public type PermissionResponse = {
        /** "granted", "denied" or "undetermined" (not asked yet). */
        status: string,
        /** Whether it is granted. */
        granted: bool,
        /** Whether asking again shows the system's dialog (false once the person said never). */
        canAskAgain: bool,
        /** When it runs out: "never". */
        expires: string,
        /** iOS's own details (location: `scope`), or null. */
        ios?,
        /** Android's own details (location: `accuracy`), or null. */
        android?,
    };

    /** The values a PermissionResponse's `status` takes. */
    public static class PermissionStatus
    {
        /** The person allowed it. */
        public static GRANTED = "granted";

        /** The person refused it, or the system does not allow it. */
        public static DENIED = "denied";

        /** Not asked yet: asking shows the system's prompt. */
        public static UNDETERMINED = "undetermined";
    }

    /**
     * What a permission hook gives (Expo's `[permission, requestPermission, getPermission]`, an object until ASL has
     * tuples).
     *
     * @example
     * const camera = useCameraPermissions();
     * if (camera.permission == null) { return <View />; }
     * if (!camera.permission.granted) { return <Button title="Allow" onPress={() => camera.request()} />; }
     */
    public class PermissionHook
    {
        /** The permission as last read; null until it has been read once (the component's first render). */
        public permission: PermissionResponse;

        /** Asks the person (when the system still may) and gives the answer; the component renders with it. */
        public request: () => Promise<PermissionResponse>;

        /** Reads the permission again without asking; the component renders with it. */
        public get: () => Promise<PermissionResponse>;

        /**
         * @param permission The permission as last read, or null.
         * @param request What asks for it.
         * @param get What reads it.
         */
        public PermissionHook(permission: PermissionResponse, request: () => Promise<PermissionResponse>, get: () => Promise<PermissionResponse>)
        {
            self.permission = permission;
            self.request = request;
            self.get = get;
        }
    }

    /**
     * The way to the host: a call goes out among the screens' requests (`{ op: "expo", id, method, args }`), its answer
     * comes back through the host's glue (`answer`), and the host's own events (`emit`) reach whoever listens (`on`).
     * Expo's modules are built on it; an app rarely needs it.
     */
    public static class Bridge
    {
        private static waiting = new Map<int, (value: any, error: string) => void>();
        private static calls = 0;
        private static names = new List<string>();
        private static listeners = new List<(data: any) => void>();

        /**
         * Calls one of the host's methods.
         *
         * @param method The method, e.g. "notifications.schedule".
         * @param args Its arguments, an object (or null).
         * @returns Its answer (JSON read), once the host gives it.
         * @throws InvalidOperationException The host's error, when the call failed.
         */
        public static function call(method: string, args: any): Promise<any>
        {
            Bridge.calls = Bridge.calls + 1;
            const id = Bridge.calls;
            return new Promise<any>((resolve, reject) => {
                Bridge.waiting.set(id, (value: any, error: string) => {
                    if (error != null && error.length > 0) { reject(new InvalidOperationException(error)); }
                    else { resolve(value); }
                });
                Screens.request({ op: "expo", id, method, args });
            });
        }

        /**
         * Calls one of the host's methods without waiting for an answer.
         *
         * @param method The method, e.g. "haptics.feel".
         * @param args Its arguments, an object (or null).
         */
        public static function send(method: string, args: any) { Screens.request({ op: "expo", id: 0, method, args }); }

        /**
         * The host's answer to a call. Called by the host's glue, not by an app.
         *
         * @param id The call's number.
         * @param json Its answer, JSON text.
         * @param error What went wrong; empty when nothing did.
         */
        public static function answer(id: int, json: string, error: string)
        {
            if (!Bridge.waiting.has(id)) { return; }
            const settle = Bridge.waiting.get(id);
            Bridge.waiting.removeKey(id);
            settle(error != null && error.length > 0 ? null : JSON.parse(json), error);
        }

        /**
         * Listens to one of the host's events.
         *
         * @param name The event, e.g. "notification_received", "sensor:3", "ble.scan".
         * @param listener Hears each one's data (JSON read).
         * @returns The subscription that stops it.
         */
        public static function on(name: string, listener: (data: any) => void): Subscription
        {
            Bridge.names.add(name);
            Bridge.listeners.add(listener);
            return new Subscription(() => {
                const at = Bridge.listeners.indexOf(listener);
                if (at >= 0) { Bridge.listeners.removeAt(at); Bridge.names.removeAt(at); }
            });
        }

        /**
         * One of the host's events, to everyone listening to it. Called by the host's glue, not by an app.
         *
         * @param name The event.
         * @param json Its data, JSON text.
         */
        public static function emit(name: string, json: string)
        {
            const data = JSON.parse(json);
            const names = Bridge.names.toList();
            const listeners = Bridge.listeners.toList();
            for (let i = 0; i < listeners.count(); i++) { if (names.get(i) == name) { listeners.get(i)(data); } }
        }

        /**
         * How many listen to an event.
         *
         * @param name The event.
         * @returns The number of listeners.
         */
        public static function listening(name: string): int { return Bridge.names.count(n => n == name); }
    }

    /**
     * A permission read and asked for, the same way for every module.
     *
     * The names: "camera", "microphone", "notifications", "motion", "mediaLibrary", "tracking", "location",
     * "locationBackground", "bluetooth".
     */
    public static class Permissions
    {
        /**
         * Reads a permission without asking.
         *
         * @param name The permission, e.g. "camera".
         * @returns Its state now.
         */
        public static async function get(name: string): Promise<PermissionResponse>
        {
            const answer: PermissionResponse = await Bridge.call("permissions.get", { name });
            return answer;
        }

        /**
         * Asks the person for a permission, when the system still may (else answers its state).
         *
         * @param name The permission, e.g. "notifications".
         * @param options What the permission takes, or null (notifications: `{ ios: { allowAlert, allowBadge, allowSound } }`).
         * @returns Its state once the person chose.
         */
        public static async function request(name: string, options: any): Promise<PermissionResponse>
        {
            const answer: PermissionResponse = await Bridge.call("permissions.request", { name, options });
            return answer;
        }
    }
}
