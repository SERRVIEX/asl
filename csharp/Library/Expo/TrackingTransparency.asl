// Expo's expo-tracking-transparency: Apple's App Tracking Transparency, asked before the app tracks the person across
// apps (iOS and macOS; Android asks nothing and answers granted), and the advertising identifier. app.json's plugins list
// "expo-tracking-transparency" (iOS's NSUserTrackingUsageDescription; Android's advertising ID).
//
//     const tracking = await requestTrackingPermissionsAsync();
//     if (tracking.granted) { const id = await getAdvertisingIdAsync(); }
module Expo.TrackingTransparency
{
    import { Bridge, PermissionResponse, PermissionHook, Permissions } from Expo;
    import { useState, useEffect } from React.Hooks;
    import { Platform } from React.Native;
    import { Promise } from System;

    let advertisingId: string = null;

    /**
     * The tracking permission, without asking.
     *
     * @returns Its state now (granted on Android, which asks nothing).
     */
    public function getTrackingPermissionsAsync(): Promise<PermissionResponse> { return read(Permissions.get("tracking")); }

    /**
     * Shows Apple's App Tracking Transparency prompt, when it has not been answered yet. Ask while the app is in front.
     *
     * @returns Its state once the person chose (granted on Android).
     * @example
     * const tracking = await requestTrackingPermissionsAsync();
     * if (tracking.granted) { ads.personalize(); }
     */
    public function requestTrackingPermissionsAsync(): Promise<PermissionResponse> { return read(Permissions.request("tracking", null)); }

    /**
     * Whether the system asks for tracking: iOS and macOS (App Tracking Transparency).
     *
     * @returns True on iOS and macOS.
     */
    public function isAvailable(): bool { return Platform.OS == "ios" || Platform.OS == "macos"; }

    /**
     * The advertising identifier as last read (each permission read or request reads it again).
     *
     * @returns iOS's IDFA (all zeros until tracking is allowed), Google's advertising ID on Android, or null when none.
     */
    public function getAdvertisingId(): string { return advertisingId; }

    /**
     * Reads the advertising identifier now.
     *
     * @returns iOS's IDFA (all zeros until tracking is allowed), Google's advertising ID on Android, or null when none.
     */
    public async function getAdvertisingIdAsync(): Promise<string>
    {
        const id = await Bridge.call("tracking.advertisingId", null);
        advertisingId = id;
        return advertisingId;
    }

    /**
     * The tracking permission, read as the component mounts, and the functions that ask.
     *
     * @returns `{ permission, request, get }` (Expo's `[status, request, get]`).
     */
    public function useTrackingPermissions(): PermissionHook
    {
        const permission = useState<PermissionResponse>(null);
        useEffect(() => { getTrackingPermissionsAsync().then(p => { permission.set(p); return p; }); }, []);
        return new PermissionHook(permission.value,
            () => requestTrackingPermissionsAsync().then(p => { permission.set(p); return p; }),
            () => getTrackingPermissionsAsync().then(p => { permission.set(p); return p; }));
    }

    // A permission's answer, the identifier read again after it
    function read(asked: Promise<PermissionResponse>): Promise<PermissionResponse>
    {
        return asked.then(p => { getAdvertisingIdAsync(); return p; });
    }
}
