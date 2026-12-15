// Expo's expo-location: where the device is (GPS and the network), once or watched, the compass heading, and addresses
// to places and back. Android, iOS and macOS; Windows and Linux have none (hasServicesEnabledAsync is false). app.json's
// plugins list "expo-location" (the permissions, and iOS's words for them).
//
//     const permission = await requestForegroundPermissionsAsync();
//     if (!permission.granted) { return; }
//     const here = await getCurrentPositionAsync({ accuracy: Accuracy.High });   // here.coords.latitude, longitude
//     const sub = await watchPositionAsync({ accuracy: Accuracy.Balanced, distanceInterval: 10 }, at => move(at.coords));
//     const places = await reverseGeocodeAsync({ latitude: here.coords.latitude, longitude: here.coords.longitude });
module Expo.Location
{
    import { Bridge, Subscription, PermissionResponse, PermissionHook, Permissions } from Expo;
    import { useState, useEffect } from React.Hooks;
    import { Promise, DateTime } from System;

    /** Where the device is, and how it moves. */
    public type LocationObjectCoords = {
        /** Degrees north of the equator (south negative). */
        latitude: double,
        /** Degrees east of Greenwich (west negative). */
        longitude: double,
        /** Metres above sea level; null when unknown. */
        altitude?: double,
        /** How far off the position may be, in metres; null when unknown. */
        accuracy?: double,
        /** How far off the altitude may be, in metres; null when unknown. */
        altitudeAccuracy?: double,
        /** Where it moves to, in degrees from north; null when unknown or still. */
        heading?: double,
        /** How fast it moves, in metres a second; null when unknown. */
        speed?: double,
    };

    /** A position. */
    public type LocationObject = {
        /** Where. */
        coords: LocationObjectCoords,
        /** When it was found, in Unix milliseconds. */
        timestamp: double,
        /** Whether it came from a simulated location (a test tool), not the device's. */
        mocked?: bool,
    };

    /** How a position is found. */
    public type LocationOptions = {
        /** How exact, as Accuracy says (Balanced by default). Higher is slower and costs more battery. */
        accuracy?: int,
        /** Watched positions at most this often, in milliseconds (Android's; iOS goes by distance). */
        timeInterval?: int,
        /** Watched positions only after moving this far, in metres. */
        distanceInterval?: double,
        /** Android's dialog to turn location on (not shown here: the person's settings). */
        mayShowUserSettingsDialog?: bool,
    };

    /** Which last known position is good enough. */
    public type LocationLastKnownOptions = {
        /** No older than this, in milliseconds. */
        maxAge?: double,
        /** No less accurate than this, in metres. */
        requiredAccuracy?: double,
    };

    /** Where the device faces. */
    public type LocationHeadingObject = {
        /** Degrees from true (geographic) north; -1 when unknown. */
        trueHeading: double,
        /** Degrees from magnetic north. */
        magHeading: double,
        /** How good it is: 3 high, 2 medium, 1 low, 0 none. */
        accuracy: int,
    };

    /** A place an address names. */
    public type LocationGeocodedLocation = {
        /** Degrees north. */
        latitude: double,
        /** Degrees east. */
        longitude: double,
        /** Metres above sea level, when known. */
        altitude?: double,
        /** How far off it may be, in metres, when known. */
        accuracy?: double,
    };

    /** An address at a place. Each part null when the system does not know it. */
    public type LocationGeocodedAddress = {
        /** The city or town. */
        city?: string,
        /** The part of the city. */
        district?: string,
        /** The building's number. */
        streetNumber?: string,
        /** The street. */
        street?: string,
        /** The state or province. */
        region?: string,
        /** The county. */
        subregion?: string,
        /** The country's name. */
        country?: string,
        /** The postal code. */
        postalCode?: string,
        /** The place's name (a building, a landmark). */
        name?: string,
        /** The country's ISO code: "RO", "US". */
        isoCountryCode?: string,
        /** The time zone: "Europe/Bucharest". */
        timezone?: string,
        /** The whole address as one line (Android's). */
        formattedAddress?: string,
    };

    /** What finds the location. */
    public type LocationProviderStatus = {
        /** Whether location is on in the system's settings. */
        locationServicesEnabled: bool,
        /** Whether the app may be located in the background (not yet: false). */
        backgroundModeEnabled?: bool,
        /** Whether GPS can be used. */
        gpsAvailable?: bool,
        /** Whether the network (Wi-Fi, cells) can be used. */
        networkAvailable?: bool,
        /** Whether positions other apps asked for can be used. */
        passiveAvailable?: bool,
    };

    /** How exact a position is: higher is slower and costs more battery. */
    public static class Accuracy
    {
        /** About 3 km. */
        public static Lowest = 1;
        /** About 1 km. */
        public static Low = 2;
        /** About 100 m. */
        public static Balanced = 3;
        /** About 10 m. */
        public static High = 4;
        /** As exact as the device can. */
        public static Highest = 5;
        /** As exact as the device can, for following a route. */
        public static BestForNavigation = 6;
    }

    // ---- permissions ----

    /** @returns The permission to be located while the app is used (`ios.scope`: "whenInUse" or "always"; `android.accuracy`: "fine" or "coarse"). */
    public function getForegroundPermissionsAsync(): Promise<PermissionResponse> { return Permissions.get("location"); }

    /**
     * Asks to locate the device while the app is used.
     *
     * @returns The permission once the person chose.
     * @example
     * const permission = await requestForegroundPermissionsAsync();
     * if (!permission.granted) { return; }
     */
    public function requestForegroundPermissionsAsync(): Promise<PermissionResponse> { return Permissions.request("location", null); }

    /** @returns The permission to be located always, the app away too. */
    public function getBackgroundPermissionsAsync(): Promise<PermissionResponse> { return Permissions.get("locationBackground"); }

    /**
     * Asks to locate the device always, the app away too. Ask after the foreground permission was granted.
     *
     * @returns The permission once the person chose.
     */
    public function requestBackgroundPermissionsAsync(): Promise<PermissionResponse> { return Permissions.request("locationBackground", null); }

    /**
     * Expo's older name for requestForegroundPermissionsAsync.
     *
     * @returns The permission once the person chose.
     * @deprecated Use requestForegroundPermissionsAsync.
     */
    public function requestPermissionsAsync(): Promise<PermissionResponse> { return requestForegroundPermissionsAsync(); }

    /** @returns `{ permission, request, get }` for the foreground permission, read as the component mounts. */
    public function useForegroundPermissions(): PermissionHook { return usePermission("location"); }

    /** @returns `{ permission, request, get }` for the background permission, read as the component mounts. */
    public function useBackgroundPermissions(): PermissionHook { return usePermission("locationBackground"); }

    function usePermission(name: string): PermissionHook
    {
        const permission = useState<PermissionResponse>(null);
        useEffect(() => { Permissions.get(name).then(p => { permission.set(p); return p; }); }, []);
        return new PermissionHook(permission.value,
            () => Permissions.request(name, null).then(p => { permission.set(p); return p; }),
            () => Permissions.get(name).then(p => { permission.set(p); return p; }));
    }

    // ---- positions ----

    /**
     * Where the device is now, found at Balanced accuracy.
     *
     * @returns The position.
     */
    public function getCurrentPositionAsync(): Promise<LocationObject> { return getCurrentPositionAsync({}); }

    /**
     * Where the device is now.
     *
     * @param options How exact (`accuracy`).
     * @returns The position.
     * @throws InvalidOperationException When location is off, not allowed, or not on this platform.
     * @example
     * const here = await getCurrentPositionAsync({ accuracy: Accuracy.High });
     * map.center(here.coords.latitude, here.coords.longitude);
     */
    public async function getCurrentPositionAsync(options: LocationOptions): Promise<LocationObject>
    {
        const at: LocationObject = await Bridge.call("location.current", { accuracy: options.accuracy ?? Accuracy.Balanced });
        return at;
    }

    /**
     * The last position the device knew, none looked for: fast, maybe old.
     *
     * @returns The position, or null when none.
     */
    public function getLastKnownPositionAsync(): Promise<LocationObject> { return getLastKnownPositionAsync({}); }

    /**
     * The last position the device knew, when it is good enough.
     *
     * @param options How old (`maxAge`) and how inexact (`requiredAccuracy`) it may be.
     * @returns The position, or null when none is good enough.
     */
    public async function getLastKnownPositionAsync(options: LocationLastKnownOptions): Promise<LocationObject>
    {
        const known = await Bridge.call("location.last", null);
        if (known == null) { return null; }
        const at: LocationObject = known;
        if (options.maxAge != null && (double)DateTime.now().unixMilliseconds - at.timestamp > options.maxAge) { return null; }
        if (options.requiredAccuracy != null && at.coords.accuracy != null && at.coords.accuracy > options.requiredAccuracy) { return null; }
        return at;
    }

    /**
     * Each new position, as the device moves.
     *
     * @param options How exact, and how often (`timeInterval`, `distanceInterval`).
     * @param callback Hears each position.
     * @returns The subscription that stops watching.
     */
    public async function watchPositionAsync(options: LocationOptions, callback: (location: LocationObject) => void): Promise<Subscription>
    {
        return await watchPositionAsync(options, callback, null);
    }

    /**
     * Each new position, as the device moves.
     *
     * @param options How exact, and how often (`timeInterval`, `distanceInterval`).
     * @param callback Hears each position.
     * @param errorHandler Hears why watching could not start; null to have the promise reject instead.
     * @returns The subscription that stops watching.
     * @example
     * const sub = await watchPositionAsync({ accuracy: Accuracy.Balanced, distanceInterval: 10 }, at => move(at.coords));
     * sub.remove();
     */
    public async function watchPositionAsync(options: LocationOptions, callback: (location: LocationObject) => void, errorHandler: (reason: string) => void): Promise<Subscription>
    {
        try
        {
            const id: int = await Bridge.call("location.watch", { accuracy: options.accuracy ?? Accuracy.Balanced, timeInterval: options.timeInterval ?? 0, distanceInterval: options.distanceInterval ?? 0.0 });
            const heard = Bridge.on("location:" + id, (data: any) => { const at: LocationObject = data; callback(at); });
            return new Subscription(() => { heard.remove(); Bridge.send("location.unwatch", { id }); });
        }
        catch (Exception e)
        {
            if (errorHandler != null) { errorHandler(e.message()); return new Subscription(null); }
            throw e;
        }
    }

    // ---- the compass ----

    /**
     * Where the device faces now.
     *
     * @returns The heading.
     * @throws InvalidOperationException When the device has no compass (a Mac).
     */
    public async function getHeadingAsync(): Promise<LocationHeadingObject>
    {
        const heading: LocationHeadingObject = await Bridge.call("location.headingCurrent", null);
        return heading;
    }

    /**
     * Each new heading, as the device turns.
     *
     * @param callback Hears each heading.
     * @returns The subscription that stops watching.
     * @throws InvalidOperationException When the device has no compass.
     */
    public async function watchHeadingAsync(callback: (heading: LocationHeadingObject) => void): Promise<Subscription>
    {
        const id: int = await Bridge.call("location.headingWatch", null);
        const heard = Bridge.on("heading:" + id, (data: any) => { const heading: LocationHeadingObject = data; callback(heading); });
        return new Subscription(() => { heard.remove(); Bridge.send("location.headingUnwatch", { id }); });
    }

    // ---- addresses ----

    /**
     * The places an address names.
     *
     * @param address The address, as a person writes it.
     * @returns The places found (several when it is unclear; none when nothing matches).
     */
    public async function geocodeAsync(address: string): Promise<LocationGeocodedLocation[]>
    {
        const found: LocationGeocodedLocation[] = await Bridge.call("location.geocode", { address });
        return found;
    }

    /**
     * The addresses at a place.
     *
     * @param location The place: `latitude` and `longitude`.
     * @returns The addresses found, nearest first.
     * @example
     * const places = await reverseGeocodeAsync({ latitude: here.coords.latitude, longitude: here.coords.longitude });
     * city.set(places.length > 0 ? places[0].city : null);
     */
    public async function reverseGeocodeAsync(location: { latitude: double, longitude: double }): Promise<LocationGeocodedAddress[]>
    {
        const found: LocationGeocodedAddress[] = await Bridge.call("location.reverseGeocode", { latitude: location.latitude, longitude: location.longitude });
        return found;
    }

    // ---- the services ----

    /** @returns Whether location is on in the system's settings (false on Windows and Linux). */
    public async function hasServicesEnabledAsync(): Promise<bool>
    {
        const on: bool = await Bridge.call("location.services", null);
        return on;
    }

    /** @returns What can find the location: GPS, the network, and whether location is on. */
    public async function getProviderStatusAsync(): Promise<LocationProviderStatus>
    {
        const status: LocationProviderStatus = await Bridge.call("location.providerStatus", null);
        return status;
    }

    /**
     * Android's dialog to turn on the network's location. Not shown here: the system's settings are the person's.
     *
     * @returns True.
     */
    public function enableNetworkProviderAsync(): Promise<bool> { return Promise.resolve(true); }

    /**
     * Whether positions can be had while the app is away. Not yet: that needs Expo's TaskManager.
     *
     * @returns False.
     */
    public function isBackgroundLocationAvailableAsync(): Promise<bool> { return Promise.resolve(false); }

    /**
     * Positions while the app is away. Not yet: it needs Expo's TaskManager. Use watchPositionAsync while the app is open.
     *
     * @param taskName The task that would hear them.
     * @param options How exact, and how often.
     * @returns A promise that rejects.
     */
    public function startLocationUpdatesAsync(taskName: string, options: LocationOptions): Promise<bool>
    {
        return Promise.reject<bool>(new InvalidOperationException("Location updates in the background are not available yet: watchPositionAsync while the app is open"));
    }
}
