// Expo's expo-camera: <CameraView> shows a camera ("back" or "front") filling its box, and through its ref takes
// pictures. Android, iOS, macOS and Linux (Godot's cameras; none on Windows). app.json's plugins must list
// "expo-camera" (the permission, and its words on iOS).
//
//     const camera = useCameraPermissions();
//     if (camera.permission == null || !camera.permission.granted) { return <Button title="Allow" onPress={() => camera.request()} />; }
//     const view = useRef<CameraViewRef>(null);
//     <CameraView ref={view} facing="front" style={{ flexGrow: 1 }} onCameraReady={() => ready.set(true)} />
//     const photo = await view.value.takePictureAsync({ quality: 0.8 });   // photo.uri, photo.width, photo.height
module Expo.Camera
{
    import { Bridge, Subscription, PermissionResponse, PermissionHook, Permissions } from Expo;
    import { Tag, Events, Components, StyleSheet } from React;
    import { Ref, useState, useEffect, useCallback, useImperativeHandle } from React.Hooks;
    import { View, Image } from React.Native;
    import { Promise } from System;

    /** Which camera: the one on the back, or the selfie camera. */
    public type CameraType = "back" | "front";

    /** How a picture is taken. */
    public type CameraPictureOptions = {
        /** 0 to 1: the JPEG's quality (1 the default). */
        quality?: double,
        /** The picture's bytes in `base64` too. */
        base64?: bool,
        /** Its EXIF data (not read here). */
        exif?: bool,
        /** Expo's: saved as it is, faster (always here). */
        skipProcessing?: bool,
    };

    /** A picture taken. */
    public type CameraCapturedPicture = {
        /** The JPEG, file:// in the app's folders. */
        uri: string,
        /** In pixels. */
        width: int,
        /** In pixels. */
        height: int,
        /** Its bytes, when `base64` was asked for. */
        base64?: string,
        /** Its EXIF data (null here). */
        exif?,
    };

    /**
     * What a CameraView's `ref` holds: what takes its pictures.
     *
     * @example
     * const view = useRef<CameraViewRef>(null);
     * <CameraView ref={view} />
     * const photo = await view.value.takePictureAsync({ quality: 0.8 });
     */
    public class CameraViewRef
    {
        private id: int;

        /** @param id The host's number for the camera. */
        public CameraViewRef(id: int) { self.id = id; }

        /**
         * The picture the camera shows now, saved as a JPEG.
         *
         * @returns The picture.
         * @throws InvalidOperationException Before the camera is ready.
         */
        public async function takePictureAsync(): Promise<CameraCapturedPicture> { return await self.takePictureAsync({}); }

        /**
         * The picture the camera shows now, saved as a JPEG.
         *
         * @param options Its quality, and whether its bytes come as base64 too.
         * @returns The picture: its uri, width and height.
         * @throws InvalidOperationException Before the camera is ready.
         */
        public async function takePictureAsync(options: CameraPictureOptions): Promise<CameraCapturedPicture>
        {
            const picture: CameraCapturedPicture = await Bridge.call("camera.takePicture", { id: self.id, quality: options.quality ?? 1.0, base64: options.base64 ?? false });
            return picture;
        }

        /**
         * Stops the camera for a while; its last frame stays.
         *
         * @returns True.
         */
        public function pausePreview(): Promise<bool> { Bridge.send("camera.pause", { id: self.id }); return Promise.resolve(true); }

        /**
         * Starts the camera again after `pausePreview`.
         *
         * @returns True.
         */
        public function resumePreview(): Promise<bool> { Bridge.send("camera.resume", { id: self.id }); return Promise.resolve(true); }

        /**
         * The sizes it takes pictures at.
         *
         * @returns The frame's size ("1920x1080"), once one came; empty before.
         */
        public async function getAvailablePictureSizesAsync(): Promise<string[]>
        {
            const sizes: string[] = await Bridge.call("camera.sizes", { id: self.id });
            return sizes;
        }
    }

    // A camera being opened for a CameraView, and closed when it goes (even before the host answered)
    class CameraOpening
    {
        private id: int = 0;
        private closed: bool = false;
        private ready: Subscription = null;
        private onReady: (size: string) => void;
        private onOpen: (id: int) => void;

        /**
         * @param facing "back" or "front".
         * @param mirror Whether the front camera is mirrored.
         * @param onOpen Hears the camera's id.
         * @param onReady Hears its size: "1280x720".
         * @param onMountError Hears why it did not open.
         */
        public CameraOpening(facing: string, mirror: bool, onOpen: (id: int) => void, onReady: (size: string) => void, onMountError: (error: any) => void)
        {
            self.onOpen = onOpen;
            self.onReady = onReady;
            Bridge.call("camera.open", { facing, mirror })
                .then(id => { const made: int = id; self.opened(made); return made; })
                .catch(e => { if (onMountError != null) { onMountError({ message: e.message() }); } return 0; });
        }

        private function opened(id: int)
        {
            if (self.closed) { Bridge.send("camera.close", { id }); return; }
            self.id = id;
            self.ready = Bridge.on("camera.ready:" + id, (data: any) => { self.onReady("" + data.width + "x" + data.height); });
            self.onOpen(id);
        }

        /** Closes the camera (when it opens later, at once). */
        public function close()
        {
            self.closed = true;
            if (self.ready != null) { self.ready.remove(); }
            if (self.id != 0) { Bridge.send("camera.close", { id: self.id }); }
        }
    }

    /** A CameraView's props. */
    public type CameraViewProps = {
        /** The reconciler's key. */
        key?: string,
        /** Its box (give it a size: `flexGrow: 1`, a width and a height). */
        style?,
        /** Which camera: "back" (the default) or "front". */
        facing?: string,
        /** Shows the picture mirrored (the front camera is by itself). */
        mirror?: bool,
        /** False pauses the camera (its last frame stays). */
        active?: bool,
        /** What takes pictures: `useRef<CameraViewRef>(null)`. */
        ref?: Ref<CameraViewRef>,
        /** Called once the first frame came: pictures can be taken. */
        onCameraReady?: Events.Handler,
        /** Called when the camera could not open, with `{ message }`. */
        onMountError?: (error: any) => void,
        /** What is drawn over the picture (buttons, a frame). */
        children?: any[],
    };

    /**
     * A camera in a box: its picture covers the box (cut to fit), children over it. Ask for the camera's permission first.
     *
     * @param props Which camera, its ref, and what to call when it is ready.
     * @returns The view.
     * @example
     * const view = useRef<CameraViewRef>(null);
     * <CameraView ref={view} facing="front" style={{ flexGrow: 1 }} onCameraReady={() => ready.set(true)}>
     *     <Button title="Take" onPress={shoot} />
     * </CameraView>
     */
    public function CameraView({
        key = "", style = null, facing = "back", mirror = false, active = true, ref = null, onCameraReady = null, onMountError = null, children = null,
    }: CameraViewProps): Tag
    {
        return Components.use("CameraView", key, () => CameraViewBody(style, facing, mirror, active, ref, onCameraReady, onMountError, children));
    }

    private function CameraViewBody(style, facing: string, mirror: bool, active: bool, ref: Ref<CameraViewRef>, onCameraReady: Events.Handler,
        onMountError: (error: any) => void, children: any[]): Tag
    {
        const session = useState(0);
        const frame = useState("");

        // Opened while it is on screen, closed after
        useEffect(() => {
            const opening = new CameraOpening(facing, mirror, (id: int) => { session.set(id); }, (size: string) => {
                frame.set(size);
                if (onCameraReady != null) { onCameraReady(); }
            }, onMountError);
            return () => { opening.close(); };
        }, []);

        useEffect(() => { if (session.value != 0) { Bridge.send("camera.facing", { id: session.value, facing, mirror }); } }, [facing, mirror, session.value]);
        useEffect(() => { if (session.value != 0) { Bridge.send(active ? "camera.resume" : "camera.pause", { id: session.value }); } }, [active, session.value]);

        if (ref != null) { useImperativeHandle<CameraViewRef>(ref, () => new CameraViewRef(session.value), [session.value]); }

        // The camera's picture once its first frame came (its size in the source: a new size, a new picture)
        const picture = frame.value.length > 0
            ? Image({ source: "devicekit:camera:" + session.value + "@" + frame.value, resizeMode: "cover", style: StyleSheet.absoluteFill })
            : null;
        return View({ style: [{ overflow: "hidden", backgroundColor: "#000000" }, style], children: [picture, children] });
    }

    // ---- permissions ----

    /** @returns The camera's permission now. */
    public function getCameraPermissionsAsync(): Promise<PermissionResponse> { return Permissions.get("camera"); }

    /** @returns The camera's permission once the person chose. */
    public function requestCameraPermissionsAsync(): Promise<PermissionResponse> { return Permissions.request("camera", null); }

    /** @returns The microphone's permission now. */
    public function getMicrophonePermissionsAsync(): Promise<PermissionResponse> { return Permissions.get("microphone"); }

    /** @returns The microphone's permission once the person chose. */
    public function requestMicrophonePermissionsAsync(): Promise<PermissionResponse> { return Permissions.request("microphone", null); }

    /**
     * The camera's permission, read as the component mounts, and the functions that ask.
     *
     * @returns `{ permission, request, get }` (Expo's `[permission, requestPermission, getPermission]`).
     * @example
     * const camera = useCameraPermissions();
     * if (camera.permission == null) { return <View />; }
     * if (!camera.permission.granted) { return <Button title="Allow the camera" onPress={() => camera.request()} />; }
     */
    public function useCameraPermissions(): PermissionHook { return usePermission("camera"); }

    /** @returns `{ permission, request, get }` for the microphone, read as the component mounts. */
    public function useMicrophonePermissions(): PermissionHook { return usePermission("microphone"); }

    function usePermission(name: string): PermissionHook
    {
        const permission = useState<PermissionResponse>(null);
        useEffect(() => { Permissions.get(name).then(p => { permission.set(p); return p; }); }, []);
        return new PermissionHook(permission.value,
            () => Permissions.request(name, null).then(p => { permission.set(p); return p; }),
            () => Permissions.get(name).then(p => { permission.set(p); return p; }));
    }

    /** @returns Whether this platform has cameras (Android, iOS, macOS, Linux; not Windows). */
    public async function isAvailableAsync(): Promise<bool>
    {
        const available: bool = await Bridge.call("camera.available", null);
        return available;
    }

    /** Expo's Camera object: the permissions and availability, by its name. */
    public static class Camera
    {
        /** @returns The camera's permission now. */
        public static function getCameraPermissionsAsync(): Promise<PermissionResponse> { return Permissions.get("camera"); }

        /** @returns The camera's permission once the person chose. */
        public static function requestCameraPermissionsAsync(): Promise<PermissionResponse> { return Permissions.request("camera", null); }

        /** @returns The microphone's permission now. */
        public static function getMicrophonePermissionsAsync(): Promise<PermissionResponse> { return Permissions.get("microphone"); }

        /** @returns The microphone's permission once the person chose. */
        public static function requestMicrophonePermissionsAsync(): Promise<PermissionResponse> { return Permissions.request("microphone", null); }

        /** @returns Whether this platform has cameras. */
        public static function isAvailableAsync(): Promise<bool> { return Expo.Camera.isAvailableAsync(); }
    }
}
