// Expo's expo-notifications: local notifications shown now or scheduled (every trigger Expo has), what the app does
// with one due while it is in front, the person's answers (taps, buttons, replies), categories of buttons, Android's
// channels and groups, the badge, and permissions. Android, iOS and macOS (DeviceKit); elsewhere the lists are empty
// and scheduling rejects.
//
//     setNotificationHandler({ handleNotification: n => ({ shouldShowBanner: true, shouldShowList: true,
//         shouldPlaySound: true, shouldSetBadge: false }) });
//     const id = await scheduleNotificationAsync({ content: { title: "Crops are ready", data: { field: 3 } },
//         trigger: { type: SchedulableTriggerInputTypes.DAILY, hour: 9, minute: 0 } });
//     addNotificationResponseReceivedListener(response => open(response.notification.request.content.data.field));
module Expo.Notifications
{
    import { Bridge, Subscription, PermissionResponse, Permissions } from Expo;
    import { useState, useEffect } from React.Hooks;
    import { List } from System.Collections;
    import { Promise, Guid } from System;

    // ---- shapes ----

    /** What a notification says, and how it shows. */
    public type NotificationContentInput = {
        /** Its title. */
        title?: string,
        /** A line under the title. */
        subtitle?: string,
        /** Its text. */
        body?: string,
        /** Anything the app wants back when it comes or is tapped: `response.notification.request.content.data`. */
        data?,
        /** The app icon's badge number it sets. */
        badge?: int,
        /** true the system's sound, false none, or the file name of one of app.json's expo-notifications sounds. */
        sound?,
        /** iOS: the launch screen shown when it opens the app. */
        launchImageName?: string,
        /** Android: how it vibrates, [wait, buzz, wait, buzz...] in milliseconds. */
        vibrate?: int[],
        /** Android: "min", "low", "default", "high" or "max" (AndroidNotificationPriority). */
        priority?: string,
        /** Android: the colour its icon is tinted, "#rrggbb". */
        color?: string,
        /** Android: it goes when tapped (true by default). */
        autoDismiss?: bool,
        /** Android: the person cannot swipe it away. */
        sticky?: bool,
        /** The category whose buttons it shows (setNotificationCategoryAsync). */
        categoryIdentifier?: string,
        /** Pictures shown with it: [{ identifier, url, type }], url a file:// in the app's folders. */
        attachments?: any[],
        /** iOS: "passive", "active", "timeSensitive" or "critical". */
        interruptionLevel?: string,
        /** iOS: notifications of one thread are grouped. */
        threadIdentifier?: string,
    };

    /** A notification asked for. */
    public type NotificationRequestInput = {
        /** Its identifier, to cancel or replace it; one is made when none is given. */
        identifier?: string,
        /** What it says. */
        content: NotificationContentInput,
        /**
         * When: null now; a number of seconds; or a trigger (`{ type: SchedulableTriggerInputTypes.DAILY, hour: 9,
         * minute: 0 }`), with `channelId` on Android.
         */
        trigger?,
    };

    /** A notification as it was asked for. */
    public type NotificationRequest = {
        /** Its identifier. */
        identifier: string,
        /** What it says (NotificationContentInput). */
        content,
        /** When it goes off, as it was given; null for now. */
        trigger,
    };

    /** A notification that came. */
    public type Notification = {
        /** When it came, in Unix milliseconds. */
        date: double,
        /** What was asked for. */
        request: NotificationRequest,
    };

    /** The person's answer to a notification. */
    public type NotificationResponse = {
        /** The notification answered. */
        notification: Notification,
        /** What they did: DEFAULT_ACTION_IDENTIFIER for a tap, else the identifier of the button pressed. */
        actionIdentifier: string,
        /** What they typed, for a button with a text input. */
        userText?: string,
    };

    /** What the app does with a notification due while it is in front. */
    public type NotificationBehavior = {
        /** Shows it as a banner. */
        shouldShowBanner?: bool,
        /** Puts it in the notification list. */
        shouldShowList?: bool,
        /** Plays its sound. */
        shouldPlaySound?: bool,
        /** Sets its badge. */
        shouldSetBadge?: bool,
        /** Android's priority for it. */
        priority?: string,
    };

    /** What decides the behaviour of notifications due while the app is in front. */
    public type NotificationHandler = {
        /** Answers a NotificationBehavior, or a promise of one (`n => ({ shouldShowBanner: true })`). */
        handleNotification: (notification: Notification) => any,
        /** Called once the behaviour was told to the system. */
        handleSuccess?: (notificationId: string) => void,
        /** Called when handleNotification threw. */
        handleError?: (notificationId: string, error: Exception) => void,
    };

    /** A category's button. */
    public type NotificationAction = {
        /** What `response.actionIdentifier` is when it is pressed. */
        identifier: string,
        /** Its text. */
        buttonTitle: string,
        /** A reply field: `{ submitButtonTitle, placeholder }`; what is typed is `response.userText`. */
        textInput?,
        /** `{ opensAppToForeground (true), isDestructive, isAuthenticationRequired }`. */
        options?,
    };

    /** How a category's notifications show (iOS's options). */
    public type NotificationCategoryOptions = {
        /** Swiping it away is a response too (expo.modules.notifications.actions.DISMISS). */
        customDismissAction?: bool,
        /** Shown in CarPlay. */
        allowInCarPlay?: bool,
        /** With previews hidden, its title still shows. */
        showTitle?: bool,
        /** With previews hidden, its subtitle still shows. */
        showSubtitle?: bool,
        /** With previews hidden, what shows instead of its text. */
        previewPlaceholder?: string,
        /** Siri may read it out. */
        allowAnnouncement?: bool,
    };

    /** A category: the buttons its notifications show. */
    public type NotificationCategory = {
        /** What a notification's `categoryIdentifier` names. */
        identifier: string,
        /** Its buttons (NotificationAction). */
        actions: any[],
        /** How its notifications show (NotificationCategoryOptions). */
        options?,
    };

    /** An Android channel: how a kind of notification behaves, which the person can change in the settings. */
    public type NotificationChannelInput = {
        /** Its name in the settings. */
        name: string,
        /** How much it interrupts: an AndroidImportance. */
        importance: int,
        /** It sounds even in Do Not Disturb. */
        bypassDnd?: bool,
        /** What it is for, in the settings. */
        description?: string,
        /** The group it is listed in (setNotificationChannelGroupAsync). */
        groupId?: string,
        /** The light's colour, "#rrggbb". */
        lightColor?: string,
        /** How it shows on the lock screen: an AndroidNotificationVisibility. */
        lockscreenVisibility?: int,
        /** Its notifications set the icon's badge. */
        showBadge?: bool,
        /** A sound's file name (app.json's), or null for none. */
        sound?: string,
        /** `{ usage, contentType }`: Android's audio attributes for its sound. */
        audioAttributes?,
        /** [wait, buzz, wait, buzz...] in milliseconds. */
        vibrationPattern?: int[],
        /** Its notifications light the LED. */
        enableLights?: bool,
        /** Its notifications vibrate. */
        enableVibrate?: bool,
    };

    /** A group of Android channels, in the settings. */
    public type NotificationChannelGroupInput = {
        /** Its name. */
        name: string,
        /** What it holds. */
        description?: string,
    };

    /** The response's `actionIdentifier` for a tap on the notification itself (not one of its buttons). */
    public DEFAULT_ACTION_IDENTIFIER = "expo.modules.notifications.actions.DEFAULT";

    /** The kinds of trigger: a request's `trigger: { type, ... }`. */
    public static class SchedulableTriggerInputTypes
    {
        /** After `seconds`; again every `seconds` with `repeats` (60 at least on iOS). */
        public static TIME_INTERVAL = "timeInterval";
        /** At `date` (a DateTime, or Unix ms). */
        public static DATE = "date";
        /** Every day at `hour` and `minute`. */
        public static DAILY = "daily";
        /** Every week on `weekday` (1 is Sunday) at `hour` and `minute`. */
        public static WEEKLY = "weekly";
        /** Every month on `day` at `hour` and `minute`. */
        public static MONTHLY = "monthly";
        /** Every year on `month` (0 is January) and `day` at `hour` and `minute`. */
        public static YEARLY = "yearly";
        /** iOS and macOS: when the date components given match (`year`, `month`, `day`, `weekday`, `hour`, `minute`...), with `repeats`. */
        public static CALENDAR = "calendar";
    }

    /** How much an Android channel interrupts (Expo's numbers; Android's own are these less 2). */
    public static class AndroidImportance
    {
        /** Not known. */
        public static UNKNOWN = 0;

        /** Not set: the system decides. */
        public static UNSPECIFIED = 1;
        /** Not shown at all. */
        public static NONE = 2;
        /** In the list only, no sound or icon in the status bar. */
        public static MIN = 3;
        /** Shown, no sound. */
        public static LOW = 4;
        /** Shown, with sound. */
        public static DEFAULT = 5;
        /** Shown over what is on screen (heads-up), with sound. */
        public static HIGH = 6;
        /** As high as there is. */
        public static MAX = 7;
    }

    /** How an Android channel's notifications show on the lock screen. */
    public static class AndroidNotificationVisibility
    {
        /** Not known. */
        public static UNKNOWN = 0;
        /** Whole. */
        public static PUBLIC = 1;
        /** That one came, its text hidden. */
        public static PRIVATE = 2;
        /** Not at all. */
        public static SECRET = 3;
    }

    /** An Android notification's priority (before channels: Android 7 and older). */
    public static class AndroidNotificationPriority
    {
        /** The least: in the list only. */
        public static MIN = "min";

        /** Low: no sound. */
        public static LOW = "low";

        /** The default. */
        public static DEFAULT = "default";

        /** High: shown over what is on screen. */
        public static HIGH = "high";

        /** The most. */
        public static MAX = "max";
    }

    // ---- permissions ----

    /** @returns The notifications' permission now (iOS's settings in `ios`). */
    public function getPermissionsAsync(): Promise<PermissionResponse> { return Permissions.get("notifications"); }

    /**
     * Asks to show notifications (alerts, badges and sounds).
     *
     * @returns The permission once the person chose.
     * @example
     * const permission = await requestPermissionsAsync();
     * if (!permission.granted) { return; }
     */
    public function requestPermissionsAsync(): Promise<PermissionResponse> { return Permissions.request("notifications", null); }

    /**
     * Asks to show notifications, as the options say.
     *
     * @param options `{ ios: { allowAlert, allowBadge, allowSound, allowProvisional, allowCriticalAlerts } }`.
     * @returns The permission once the person chose.
     */
    public function requestPermissionsAsync(options: any): Promise<PermissionResponse> { return Permissions.request("notifications", options); }

    // ---- scheduling ----

    /**
     * Shows a notification now, or schedules it for later.
     *
     * @param request What it says (`content`) and when (`trigger`: null now, a number of seconds, or a trigger).
     * @returns Its identifier, to cancel or replace it with.
     * @throws InvalidOperationException When the platform has no notifications, or the trigger is not one it has.
     * @example
     * await scheduleNotificationAsync({ content: { title: "Crops are ready" }, trigger: { type: SchedulableTriggerInputTypes.DAILY, hour: 9, minute: 0 } });
     */
    public async function scheduleNotificationAsync(request: NotificationRequestInput): Promise<string>
    {
        const identifier = request.identifier ?? Guid.newV4().toString();
        const answer = await Bridge.call("notifications.schedule", { request: { identifier, content: request.content, trigger: triggerOf(request.trigger) } });
        return answer.identifier;
    }

    /**
     * Shows a notification now (Expo's older function).
     *
     * @param content What it says.
     * @returns Its identifier.
     * @deprecated Use scheduleNotificationAsync with a null trigger.
     */
    public function presentNotificationAsync(content: NotificationContentInput): Promise<string>
    {
        return scheduleNotificationAsync({ content, trigger: null });
    }

    /**
     * Cancels a scheduled notification (one shown stays: dismissNotificationAsync).
     *
     * @param identifier Its identifier.
     * @returns True.
     */
    public async function cancelScheduledNotificationAsync(identifier: string): Promise<bool>
    {
        await Bridge.call("notifications.cancel", { identifier });
        return true;
    }

    /**
     * Cancels every scheduled notification.
     *
     * @returns True.
     */
    public async function cancelAllScheduledNotificationsAsync(): Promise<bool>
    {
        await Bridge.call("notifications.cancelAll", null);
        return true;
    }

    /**
     * The notifications still to go off.
     *
     * @returns Their requests.
     */
    public async function getAllScheduledNotificationsAsync(): Promise<NotificationRequest[]>
    {
        const all: NotificationRequest[] = await Bridge.call("notifications.scheduled", null);
        return all;
    }

    /**
     * When a trigger would go off next, from now.
     *
     * @param trigger A trigger, as a request takes it.
     * @returns Unix milliseconds, or null when it never would.
     */
    public async function getNextTriggerDateAsync(trigger: any): Promise<double?>
    {
        const next = await Bridge.call("notifications.nextTriggerDate", { trigger: triggerOf(trigger) });
        if (next == null) { return null; }
        const at: double = next;
        return at;
    }

    // ---- shown ones ----

    /**
     * The notifications shown in the system's list now.
     *
     * @returns The notifications.
     */
    public async function getPresentedNotificationsAsync(): Promise<Notification[]>
    {
        const all: Notification[] = await Bridge.call("notifications.presented", null);
        return all;
    }

    /**
     * Takes a shown notification away.
     *
     * @param identifier Its identifier.
     * @returns True.
     */
    public async function dismissNotificationAsync(identifier: string): Promise<bool>
    {
        await Bridge.call("notifications.dismiss", { identifier });
        return true;
    }

    /**
     * Takes every shown notification away.
     *
     * @returns True.
     */
    public async function dismissAllNotificationsAsync(): Promise<bool>
    {
        await Bridge.call("notifications.dismissAll", null);
        return true;
    }

    // ---- in front, and answers ----

    let handler: NotificationHandler = null;
    let watching: Subscription = null;

    /**
     * What the app does with a notification due while it is in front. Without a handler none of them shows (Expo's default).
     *
     * @param given The handler (its handleNotification answers a NotificationBehavior), or null.
     * @example
     * setNotificationHandler({ handleNotification: n => ({ shouldShowBanner: true, shouldShowList: true, shouldPlaySound: true, shouldSetBadge: false }) });
     */
    public function setNotificationHandler(given: NotificationHandler)
    {
        handler = given;
        Bridge.send("notifications.setHandler", { has: given != null });
        if (given != null && watching == null) { watching = Bridge.on("notification_received", (data: any) => { decide(data); }); }
    }

    // The handler asked, its answer told to the host
    async function decide(data: any)
    {
        if (handler == null) { return; }
        const notification: Notification = data;
        const identifier = notification.request.identifier;
        try
        {
            let behavior = handler.handleNotification(notification);
            if (behavior is Promise<any>) { const later: Promise<any> = behavior; behavior = await later; }
            Bridge.send("notifications.present", { identifier, notification: data, behavior });
            if (handler.handleSuccess != null) { handler.handleSuccess(identifier); }
        }
        catch (Exception e)
        {
            Bridge.send("notifications.present", { identifier, notification: data, behavior: {} });
            if (handler.handleError != null) { handler.handleError(identifier, e); }
        }
    }

    /**
     * Hears each notification that comes while the app is in front.
     *
     * @param listener Hears the notification.
     * @returns The subscription that stops it.
     */
    public function addNotificationReceivedListener(listener: (notification: Notification) => void): Subscription
    {
        return Bridge.on("notification_received", (data: any) => { const n: Notification = data; listener(n); });
    }

    /**
     * Hears each answer: a tap on a notification, a button pressed, a reply typed.
     *
     * @param listener Hears the response.
     * @returns The subscription that stops it.
     * @example
     * addNotificationResponseReceivedListener(r => open(r.notification.request.content.data.field));
     */
    public function addNotificationResponseReceivedListener(listener: (response: NotificationResponse) => void): Subscription
    {
        return Bridge.on("notification_response", (data: any) => { const r: NotificationResponse = data; listener(r); });
    }

    /**
     * Hears when notifications were dropped while the app could not hear (Expo's, for push): never locally.
     *
     * @param listener Would hear it.
     * @returns A subscription with nothing to stop.
     */
    public function addNotificationsDroppedListener(listener: () => void): Subscription { return new Subscription(null); }

    /**
     * Stops a listener (Expo's older way: `subscription.remove()`).
     *
     * @param subscription The subscription.
     */
    public function removeNotificationSubscription(subscription: Subscription) { subscription.remove(); }

    /**
     * The answer that opened the app, or the latest one since.
     *
     * @returns The response, or null when none.
     */
    public async function getLastNotificationResponseAsync(): Promise<NotificationResponse>
    {
        const last = await Bridge.call("notifications.lastResponse", null);
        if (last == null) { return null; }
        const response: NotificationResponse = last;
        return response;
    }

    /**
     * Forgets the last answer: getLastNotificationResponseAsync gives null until the next.
     *
     * @returns True.
     */
    public async function clearLastNotificationResponseAsync(): Promise<bool>
    {
        await Bridge.call("notifications.clearLastResponse", null);
        return true;
    }

    /**
     * The last answer, and each new one as it comes; the component renders with each.
     *
     * @returns The response, or null until there is one.
     */
    public function useLastNotificationResponse(): NotificationResponse
    {
        const last = useState<NotificationResponse>(null);
        useEffect(() => {
            getLastNotificationResponseAsync().then(r => { if (r != null) { last.set(r); } return r; });
            const sub = addNotificationResponseReceivedListener(r => { last.set(r); });
            return () => { sub.remove(); };
        }, []);
        return last.value;
    }

    // ---- categories ----

    /**
     * Makes or changes a category: the buttons a notification naming it shows.
     *
     * @param identifier What a notification's `categoryIdentifier` names.
     * @param actions Its buttons.
     * @returns The category.
     */
    public async function setNotificationCategoryAsync(identifier: string, actions: NotificationAction[]): Promise<NotificationCategory>
    {
        return await setNotificationCategoryAsync(identifier, actions, null);
    }

    /**
     * Makes or changes a category: the buttons a notification naming it shows, and how it shows.
     *
     * @param identifier What a notification's `categoryIdentifier` names.
     * @param actions Its buttons (a textInput gives one a reply field).
     * @param options How its notifications show (iOS's options).
     * @returns The category.
     * @example
     * await setNotificationCategoryAsync("chat", [{ identifier: "reply", buttonTitle: "Reply", textInput: { submitButtonTitle: "Send", placeholder: "Message" } }]);
     */
    public async function setNotificationCategoryAsync(identifier: string, actions: NotificationAction[], options: NotificationCategoryOptions): Promise<NotificationCategory>
    {
        const made: NotificationCategory = await Bridge.call("notifications.setCategory", { identifier, actions, options });
        return made;
    }

    /**
     * Every category.
     *
     * @returns The categories.
     */
    public async function getNotificationCategoriesAsync(): Promise<NotificationCategory[]>
    {
        const all: NotificationCategory[] = await Bridge.call("notifications.categories", null);
        return all;
    }

    /**
     * Deletes a category.
     *
     * @param identifier Its identifier.
     * @returns Whether there was one.
     */
    public async function deleteNotificationCategoryAsync(identifier: string): Promise<bool>
    {
        const found: bool = await Bridge.call("notifications.deleteCategory", { identifier });
        return found;
    }

    // ---- Android's channels (null and [] elsewhere, as Expo's) ----

    /**
     * Makes or changes an Android channel (null elsewhere, as Expo's). Its sound, vibration and importance are the person's to change after.
     *
     * @param channelId The channel's id: what a trigger's `channelId` names.
     * @param channel Its name, importance and behaviour.
     * @returns The channel as Android has it, or null off Android.
     * @example
     * await setNotificationChannelAsync("farm", { name: "Farm", importance: AndroidImportance.HIGH });
     */
    public async function setNotificationChannelAsync(channelId: string, channel: NotificationChannelInput): Promise<any>
    {
        const given: any = { ...channel, id: channelId, importance: androidImportance(channel.importance) };
        if (channel.lockscreenVisibility != null) { given.lockscreenVisibility = androidVisibility(channel.lockscreenVisibility); }
        return await Bridge.call("notifications.setChannel", { channel: given });
    }

    /**
     * Every Android channel.
     *
     * @returns The channels ([] off Android).
     */
    public async function getNotificationChannelsAsync(): Promise<any[]>
    {
        const all: any[] = await Bridge.call("notifications.channels", null);
        return all;
    }

    /**
     * An Android channel.
     *
     * @param channelId Its id.
     * @returns The channel, or null.
     */
    public function getNotificationChannelAsync(channelId: string): Promise<any> { return Bridge.call("notifications.channel", { id: channelId }); }

    /**
     * Deletes an Android channel.
     *
     * @param channelId Its id.
     * @returns True.
     */
    public async function deleteNotificationChannelAsync(channelId: string): Promise<bool>
    {
        await Bridge.call("notifications.deleteChannel", { id: channelId });
        return true;
    }

    /**
     * Makes or changes a group of Android channels.
     *
     * @param groupId The group's id: what a channel's `groupId` names.
     * @param group Its name and description.
     * @returns The group, or null off Android.
     */
    public function setNotificationChannelGroupAsync(groupId: string, group: NotificationChannelGroupInput): Promise<any>
    {
        return Bridge.call("notifications.setChannelGroup", { group: { ...group, id: groupId } });
    }

    /**
     * Every group of Android channels.
     *
     * @returns The groups ([] off Android).
     */
    public async function getNotificationChannelGroupsAsync(): Promise<any[]>
    {
        const all: any[] = await Bridge.call("notifications.channelGroups", null);
        return all;
    }

    /**
     * Deletes a group of Android channels.
     *
     * @param groupId Its id.
     * @returns True.
     */
    public async function deleteNotificationChannelGroupAsync(groupId: string): Promise<bool>
    {
        await Bridge.call("notifications.deleteChannelGroup", { id: groupId });
        return true;
    }

    // ---- the badge ----

    /**
     * The app icon's badge number.
     *
     * @returns The number (0: none).
     */
    public async function getBadgeCountAsync(): Promise<int>
    {
        const count: int = await Bridge.call("notifications.badge", null);
        return count;
    }

    /**
     * Sets the app icon's badge number.
     *
     * @param count The number; 0 takes it away.
     * @returns Whether it was set.
     */
    public async function setBadgeCountAsync(count: int): Promise<bool>
    {
        const done: bool = await Bridge.call("notifications.setBadge", { count });
        return done;
    }

    // ---- push (not yet: needs Firebase on Android and APNs on iOS) ----

    /**
     * The device's push token. Not yet: push needs Firebase on Android and APNs on iOS.
     *
     * @returns A promise that rejects.
     */
    public function getDevicePushTokenAsync(): Promise<any>
    {
        return Promise.reject<any>(new InvalidOperationException("Push notifications are not available yet: local notifications only"));
    }

    /**
     * Expo's push token. Not yet: push is not in.
     *
     * @returns A promise that rejects.
     */
    public function getExpoPushTokenAsync(): Promise<any> { return getDevicePushTokenAsync(); }

    // ---- helpers ----

    // A trigger as the host takes it: a number of seconds is a time interval, a DateTime a date (Unix ms), and a
    // weekly or yearly one's fields as Expo's (weekday 1 is Sunday, month 0 is January)
    function triggerOf(trigger: any): any
    {
        if (trigger == null) { return null; }
        if (trigger is int || trigger is double || trigger is long) { return { type: "timeInterval", seconds: trigger, repeats: false }; }
        if (trigger is DateTime) { const at: DateTime = trigger; return { type: "date", date: at.unixMilliseconds }; }
        if (trigger.date != null && trigger.date is DateTime)
        {
            const at: DateTime = trigger.date;
            return { ...trigger, type: trigger.type ?? "date", date: at.unixMilliseconds };
        }
        return trigger;
    }

    function androidImportance(importance: int): int { return importance <= AndroidImportance.UNSPECIFIED ? 3 : importance - 2; }

    // Android's own: PUBLIC 1, PRIVATE 0, SECRET -1
    function androidVisibility(visibility: int): int
    {
        if (visibility == AndroidNotificationVisibility.PRIVATE) { return 0; }
        if (visibility == AndroidNotificationVisibility.SECRET) { return -1; }
        return 1;
    }
}
