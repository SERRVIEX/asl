// Expo's expo-image-picker: photos and videos from the device's library, or a new photo from its camera, through the
// system's own UI (Android's photo picker and camera app, iOS's PHPicker and camera, the open dialog on a computer).
// Each picked file is copied into the app's cache: its uri can be shown (<Image source={asset.uri} />), sent
// (Expo.FileSystem's uploadAsync) or kept (copyAsync into documentDirectory).
//
//     const result = await launchImageLibraryAsync({ mediaTypes: ["images"], allowsEditing: true, aspect: [1, 1], quality: 0.8 });
//     if (!result.canceled) { avatar.set(result.assets[0].uri); }
module Expo.ImagePicker
{
    import { Bridge, PermissionResponse, PermissionHook, Permissions } from Expo;
    import { useState, useEffect } from React.Hooks;
    import { Promise } from System;

    /** How a picker behaves. */
    public type ImagePickerOptions = {
        /** What may be picked: "images", "videos", "livePhotos", or a list of them (Expo's older MediaTypeOptions too). Pictures by default. */
        mediaTypes?,
        /** Cut the picture to `aspect` (its middle kept). */
        allowsEditing?: bool,
        /** The aspect `allowsEditing` cuts to, width to height: `[1, 1]` square, `[16, 9]`. */
        aspect?: int[],
        /** 0 to 1: the picture saved again as a JPEG at that quality. 1 (the default) keeps it as it is. */
        quality?: double,
        /** Several may be picked from the library. */
        allowsMultipleSelection?: bool,
        /** With `allowsMultipleSelection`: at most this many (0: as many as the system allows). */
        selectionLimit?: int,
        /** The picture's bytes in `asset.base64` too. */
        base64?: bool,
        /** The picture's EXIF data (not read here: always null). */
        exif?: bool,
        /** `launchCameraAsync`'s camera: "back" (the default) or "front". */
        cameraType?: string,
        /** Picked in the order they were chosen (the system's own order here). */
        orderedSelection?: bool,
    };

    /**
     * A picture or a video picked: its `uri` (file://, in the app's cache), `width` and `height` in pixels, `fileName`,
     * `fileSize` in bytes, `mimeType`, `type` ("image" or "video"), and `base64` when asked for.
     */
    public type ImagePickerAsset = {
        /** Where it is: a file:// uri in the app's cache. */
        uri: string,
        /** Its width in pixels. */
        width: int,
        /** Its height in pixels. */
        height: int,
        /** Its file name. */
        fileName?: string,
        /** Its size in bytes. */
        fileSize?: double,
        /** Its MIME type: "image/jpeg". */
        mimeType?: string,
        /** "image" or "video". */
        type?: string,
        /** The picture's bytes as base64, when `base64` was asked for. */
        base64?: string,
        /** Its id in the photo library, when the system gives one. */
        assetId?: string,
        /** A video's length in milliseconds. */
        duration?: double,
        /** Its EXIF data (not read here: null). */
        exif?,
    };

    /** What the person did: `canceled`, or what they picked in `assets`. */
    public type ImagePickerResult = {
        /** Whether the person closed the picker without picking. */
        canceled: bool,
        /** What was picked. */
        assets?: ImagePickerAsset[],
    };

    /** Expo's older values for `mediaTypes`. */
    public static class MediaTypeOptions
    {
        /** Pictures and videos. */
        public static All = "All";

        /** Pictures only. */
        public static Images = "Images";

        /** Videos only. */
        public static Videos = "Videos";
    }

    /** Which camera `launchCameraAsync` opens. */
    public static class CameraType
    {
        /** The one on the back. */
        public static back = "back";

        /** The selfie camera. */
        public static front = "front";
    }

    /**
     * Opens the system's photo library for one picture.
     *
     * @returns The picture picked, or `canceled`.
     */
    public function launchImageLibraryAsync(): Promise<ImagePickerResult> { return launchImageLibraryAsync({}); }

    /**
     * Opens the system's photo library (Android's photo picker, iOS's PHPicker, an open dialog on a computer).
     *
     * @param options What may be picked and what is done with it (edited to an aspect, saved at a quality).
     * @returns What was picked (copied into the app's cache), or `canceled`.
     * @example
     * const result = await launchImageLibraryAsync({ mediaTypes: ["images"], allowsEditing: true, aspect: [1, 1] });
     * if (!result.canceled) { avatar.set(result.assets[0].uri); }
     */
    public async function launchImageLibraryAsync(options: ImagePickerOptions): Promise<ImagePickerResult>
    {
        const result: ImagePickerResult = await Bridge.call("picker.library", optionsOf(options));
        return result;
    }

    /**
     * Opens the camera for a new photo.
     *
     * @returns The photo, or `canceled` (always on a computer).
     */
    public function launchCameraAsync(): Promise<ImagePickerResult> { return launchCameraAsync({}); }

    /**
     * Opens the camera for a new photo (Android's camera app, iOS's camera). Needs the camera's permission.
     *
     * @param options Which camera (`cameraType`), and what is done with the photo (edited, quality, base64).
     * @returns The photo (in the app's cache), or `canceled` (always on a computer).
     */
    public async function launchCameraAsync(options: ImagePickerOptions): Promise<ImagePickerResult>
    {
        const result: ImagePickerResult = await Bridge.call("picker.camera", optionsOf(options));
        return result;
    }

    /**
     * What a picker left when Android stopped the app while it was open. Here none: the copy is made as it answers.
     *
     * @returns An empty list.
     */
    public function getPendingResultAsync(): Promise<any[]> { return Promise.resolve<any[]>([]); }

    // ---- permissions ----

    /**
     * The photo library's permission. The system's pickers ask nothing, so it is always granted.
     *
     * @returns Granted.
     */
    public function getMediaLibraryPermissionsAsync(): Promise<PermissionResponse> { return Permissions.get("mediaLibrary"); }

    /**
     * Asks for the photo library. The system's pickers ask nothing, so it is always granted.
     *
     * @returns Granted.
     */
    public function requestMediaLibraryPermissionsAsync(): Promise<PermissionResponse> { return Permissions.request("mediaLibrary", null); }

    /**
     * Asks for the photo library, to write to it only. Always granted here.
     *
     * @param writeOnly Whether only writing is asked for.
     * @returns Granted.
     */
    public function requestMediaLibraryPermissionsAsync(writeOnly: bool): Promise<PermissionResponse> { return Permissions.request("mediaLibrary", null); }

    /**
     * The camera's permission, for `launchCameraAsync`.
     *
     * @returns Its state now.
     */
    public function getCameraPermissionsAsync(): Promise<PermissionResponse> { return Permissions.get("camera"); }

    /**
     * Asks for the camera, for `launchCameraAsync`.
     *
     * @returns Its state once the person chose.
     */
    public function requestCameraPermissionsAsync(): Promise<PermissionResponse> { return Permissions.request("camera", null); }

    /**
     * The photo library's permission, read as the component mounts, and the functions that ask.
     *
     * @returns `{ permission, request, get }` (Expo's `[status, request, get]`).
     */
    public function useMediaLibraryPermissions(): PermissionHook { return usePermission("mediaLibrary"); }

    /**
     * The camera's permission, read as the component mounts, and the functions that ask.
     *
     * @returns `{ permission, request, get }` (Expo's `[status, request, get]`).
     */
    public function useCameraPermissions(): PermissionHook { return usePermission("camera"); }

    function usePermission(name: string): PermissionHook
    {
        const permission = useState<PermissionResponse>(null);
        useEffect(() => { Permissions.get(name).then(p => { permission.set(p); return p; }); }, []);
        return new PermissionHook(permission.value,
            () => Permissions.request(name, null).then(p => { permission.set(p); return p; }),
            () => Permissions.get(name).then(p => { permission.set(p); return p; }));
    }

    // The options as the host takes them: mediaTypes always a list
    function optionsOf(options: ImagePickerOptions): any
    {
        const given: any = { ...options };
        const kinds = options.mediaTypes;
        if (kinds == null || kinds == "Images") { given.mediaTypes = ["images"]; }
        else if (kinds == "Videos") { given.mediaTypes = ["videos"]; }
        else if (kinds == "All") { given.mediaTypes = ["images", "videos"]; }
        else if (kinds is string) { given.mediaTypes = [kinds]; }
        return given;
    }
}
