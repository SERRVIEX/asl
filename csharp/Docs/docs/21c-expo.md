# Expo: the device

What React Native apps use of the device comes from Expo's modules, and ASL's library has them by the same names:
`Expo.Notifications`, `Expo.Haptics`, `Expo.Sensors`, `Expo.Camera`, `Expo.Audio`, `Expo.ImagePicker`,
`Expo.DocumentPicker`, `Expo.FileSystem`, `Expo.TrackingTransparency`, `Expo.Location`, `Expo.Ble`, `Expo.Linking` and
`Expo.WebBrowser`. Each module asks its host for device services through promises, subscriptions or hooks.

Configure the host to supply the modules and platform permissions your app needs. The command-line
runner can type-check these examples. Running them requires a host with the corresponding capabilities.

> **Note:** Permission hooks give an object where Expo gives an array: `useCameraPermissions()` gives
> `{ permission, request, get }` where Expo gives `[permission, requestPermission, getPermission]`.

## Notifications

```asl compiles
import { Debug } from System.Diagnostics;
import { Promise } from System;
import { SchedulableTriggerInputTypes, addNotificationResponseReceivedListener, requestPermissionsAsync,
    scheduleNotificationAsync, setNotificationHandler } from Expo.Notifications;

async function remindDaily(): Promise<void>
{
    const permission = await requestPermissionsAsync();
    if (!permission.granted) return;

    // What a notification due while the app is in front does (none shows without a handler)
    setNotificationHandler({
        handleNotification: n => ({ shouldShowBanner: true, shouldShowList: true, shouldPlaySound: true, shouldSetBadge: false })
    });

    const id = await scheduleNotificationAsync({
        content: { title: "Crops are ready", body: "Come harvest", data: { field: 3 } },
        trigger: { type: SchedulableTriggerInputTypes.DAILY, hour: 9, minute: 0 },
    });
    Debug.log("scheduled " + id);

    addNotificationResponseReceivedListener(response => {
        const field: int = response.notification.request.content.data.field;
        Debug.log("opened for field " + field);
    });
}

remindDaily();
```

- **Triggers:** `null` shows it now. A number is a number of seconds. Typed triggers are `TIME_INTERVAL` (`seconds`,
  `repeats`), `DATE` (`date`: a `DateTime` or Unix ms), `DAILY`, `WEEKLY` (`weekday`: 1 is Sunday), `MONTHLY`
  (`day`) and `YEARLY` (`month`: 0 is January). `CALENDAR` (date components, `repeats`) works on iOS and macOS only.
  Any trigger can carry a `channelId` on Android. `getNextTriggerDateAsync(trigger)` tells when a trigger would go off
  next.
- **Content:** `title`, `subtitle`, `body`, `data`, `badge`, and `sound` (`true`, `false`, or the file name of one of
  the host's registered sounds). `attachments` adds a picture shown with the notification. `categoryIdentifier` gives it the
  buttons of a category. On Android only: `vibrate`, `priority`, `color`, `sticky` and `autoDismiss`. On iOS only:
  `interruptionLevel`.
- **Buttons:** `setNotificationCategoryAsync("reply", [{ identifier: "answer", buttonTitle: "Reply", textInput: {
  submitButtonTitle: "Send", placeholder: "..." } }, { identifier: "later", buttonTitle: "Later", options: {
  opensAppToForeground: false } }])`. The response carries the button's `actionIdentifier` and the `userText` typed.
- **Managing them:**
  - `getAllScheduledNotificationsAsync()`, `cancelScheduledNotificationAsync(id)` and
    `cancelAllScheduledNotificationsAsync()`.
  - `getPresentedNotificationsAsync()`, `dismissNotificationAsync(id)` and `dismissAllNotificationsAsync()`.
  - `getBadgeCountAsync()` and `setBadgeCountAsync(n)`.
  - `getLastNotificationResponseAsync()`, or the hook `useLastNotificationResponse()`: the tap that opened the app.
- **Android's channels:** `setNotificationChannelAsync("farm", { name: "Farm", importance: AndroidImportance.HIGH,
  vibrationPattern: [0, 250, 250, 250], lightColor: "#FF231F7C" })`, and channel groups too. On iOS and macOS these
  give `null` and `[]`, as Expo's do.
- **Where they work:** Android, iOS and macOS. Elsewhere, scheduling rejects and the lists are empty. Push
  notifications are not in yet.

## Haptics

```asl ui
import { Tag } from React;
import { Button, View } from React.Native;
import { ImpactFeedbackStyle, NotificationFeedbackType, impactAsync, notificationAsync, selectionAsync } from Expo.Haptics;

function App(): Tag
{
    return <View>
        <Button title="Hit" onPress={() => impactAsync(ImpactFeedbackStyle.Heavy)} />
        <Button title="Done" onPress={() => notificationAsync(NotificationFeedbackType.Success)} />
        <Button title="Tick" onPress={() => selectionAsync()} />
    </View>;
}
```

Phones use their own haptic feedback, and a Mac its trackpad. On a PC the gamepad rumbles instead.
`vibrateAsync(ms, amplitude)` is a plain buzz.

## Sensors

```asl ui
import { Tag } from React;
import { useEffect, useState } from React.Hooks;
import { Text } from React.Native;
import { Accelerometer } from Expo.Sensors;

function App(): Tag
{
    const tilt = useState(0.0);
    useEffect(() => {
        Accelerometer.setUpdateInterval(100);                         // ms
        const sub = Accelerometer.addListener(m => tilt.set(m.x));    // { x, y, z, timestamp }, in g
        return () => sub.remove();
    }, []);
    return <Text>Tilt {tilt.value}</Text>;
}
```

The units are as Expo's: the gyroscope in rad/s and the magnetometer in µT. `DeviceMotion` gives `acceleration`,
`accelerationIncludingGravity`, `rotation`, `rotationRate` and `orientation`. Sensors work on phones and tablets only:
elsewhere `isAvailableAsync()` is `false`.

## Camera

```asl ui
import { Tag } from React;
import { useRef, useState } from React.Hooks;
import { Button, Image, Text, View } from React.Native;
import { CameraView, CameraViewRef, useCameraPermissions } from Expo.Camera;

function Selfie(): Tag
{
    const camera = useCameraPermissions();
    const view = useRef<CameraViewRef>(null);
    const saved = useState("");
    if (camera.permission == null) return <View />;
    if (!camera.permission.granted) return <Button title="Allow the camera" onPress={() => camera.request()} />;

    const shoot = async () => {
        const photo = await view.value.takePictureAsync({ quality: 0.8 });
        saved.set(photo.uri);
    };
    return <View style={{ flexGrow: 1 }}>
        <CameraView ref={view} facing="front" style={{ flexGrow: 1 }}>
            <Button title="Take" onPress={shoot} />
        </CameraView>
        {saved.value != "" ? <Image source={saved.value} style={{ width: 64, height: 64 }} /> : <Text>No photo yet</Text>}
    </View>;
}

function App(): Tag
{
    return <Selfie />;
}
```

The preview covers its box. The returned `uri` can be used as an `Image` source or a notification attachment.
The host controls camera availability and where the picture is saved.

## Sound

```asl ui
import { Tag } from React;
import { Button, Text, View } from React.Native;
import { AudioModule, RecordingPresets, useAudioPlayer, useAudioRecorder, useAudioRecorderState } from Expo.Audio;

function App(): Tag
{
    const recorder = useAudioRecorder(RecordingPresets.HIGH_QUALITY);
    const state = useAudioRecorderState(recorder);        // isRecording, durationMillis, metering (dB)
    const player = useAudioPlayer(recorder.uri);

    const start = async () => {
        await AudioModule.requestRecordingPermissionsAsync();
        await recorder.prepareToRecordAsync();
        recorder.record();
    };
    const stop = async () => {
        await recorder.stop();                            // recorder.uri: a WAV file
        player.replace(recorder.uri);
    };
    return <View>
        <Text>{state.isRecording ? $"Recording {state.durationMillis / 1000} s" : "Ready"}</Text>
        <Button title={state.isRecording ? "Stop" : "Record"} onPress={state.isRecording ? stop : start} />
        <Button title="Play" onPress={() => player.play()} />
    </View>;
}
```

The host resolves sound files and determines which audio formats are available. The player exposes
`volume`, `loop`, `muted`,
`playbackRate`, `seekTo(seconds)` and `replace(source)`, and `useAudioPlayerStatus(player)` reads its status.

## Photos, documents and an avatar upload

```asl compiles
import { Debug } from System.Diagnostics;
import { Promise } from System;
import { launchImageLibraryAsync } from Expo.ImagePicker;
import { getDocumentAsync } from Expo.DocumentPicker;
import { FileSystemUploadType, uploadAsync } from Expo.FileSystem;

async function changeAvatar(token: string): Promise<void>
{
    const picked = await launchImageLibraryAsync({ mediaTypes: ["images"], allowsEditing: true, aspect: [1, 1], quality: 0.8 });
    if (picked.canceled) return;

    const photo = picked.assets[0];                  // uri, width, height, fileName, fileSize, mimeType
    const sent = await uploadAsync("https://api.example.com/avatar", photo.uri, {
        httpMethod: "POST",
        uploadType: FileSystemUploadType.MULTIPART,
        fieldName: "avatar",
        headers: { Authorization: token }
    });
    Debug.log("uploaded: " + sent.status);
}

async function pickPdf(): Promise<void>
{
    const doc = await getDocumentAsync({ type: "application/pdf" });
    if (!doc.canceled) Debug.log(doc.assets[0].name);
}

changeAvatar("Bearer abc");
```

- **Pickers:** each one uses the system's own UI. Photos come from Android's photo picker, iOS's PHPicker, or the open
  dialog on a computer. `launchCameraAsync` takes a new photo with the phone's camera. `getDocumentAsync` picks files
  of any type (`type: "application/pdf"`, `["image/*", "text/plain"]`). A picked file is copied into the app's cache.
  - `allowsEditing` with `aspect` cuts the picture to that aspect, taking its middle; it is not an editor the person
    drags.
  - `quality` saves the picture again as a JPEG.
- **Files:** Expo's long-standing API (`expo-file-system/legacy`):
  - Folders: `documentDirectory` (kept) and `cacheDirectory`.
  - Reading and writing: `readAsStringAsync` and `writeAsStringAsync` (`encoding: EncodingType.Base64` for bytes),
    `getInfoAsync`.
  - Moving things: `copyAsync`, `moveAsync`, `deleteAsync`, `makeDirectoryAsync` and `readDirectoryAsync`.
  - The network: `downloadAsync` and `uploadAsync`.

  Only the app's own folders are reached. Downloads and uploads go only to the domains the host approved, as `fetch`
  does. Expo's newer `File` and `Directory` classes are synchronous, so they wait for the host to have synchronous
  calls.

## Tracking

```asl compiles
import { Debug } from System.Diagnostics;
import { Promise } from System;
import { getAdvertisingIdAsync, requestTrackingPermissionsAsync } from Expo.TrackingTransparency;

async function askToTrack(): Promise<void>
{
    const tracking = await requestTrackingPermissionsAsync();     // Apple's App Tracking Transparency prompt
    if (tracking.granted)
    {
        const id = await getAdvertisingIdAsync();
        Debug.log("advertising id " + id);
    }
}

askToTrack();
```

The host configures platform permissions and the wording of the prompt. Check the permission
result before requesting an advertising identifier. Availability depends on the device and its settings.

## Location

```asl compiles
import { Debug } from System.Diagnostics;
import { Promise } from System;
import { Accuracy, getCurrentPositionAsync, requestForegroundPermissionsAsync, reverseGeocodeAsync,
    watchPositionAsync } from Expo.Location;

async function whereAmI(): Promise<void>
{
    const permission = await requestForegroundPermissionsAsync();     // ios.scope, android.accuracy ("fine", "coarse")
    if (!permission.granted) return;

    const here = await getCurrentPositionAsync({ accuracy: Accuracy.High });
    Debug.log($"{here.coords.latitude}, {here.coords.longitude}");

    const places = await reverseGeocodeAsync({ latitude: here.coords.latitude, longitude: here.coords.longitude });
    if (places.length > 0) Debug.log(places[0].city);

    const sub = await watchPositionAsync({ accuracy: Accuracy.Balanced, distanceInterval: 10 },
        at => Debug.log("moved to " + at.coords.latitude));
}

whereAmI();
```

- A position is `{ coords: { latitude, longitude, altitude, accuracy, altitudeAccuracy, heading, speed }, timestamp,
  mocked }`.
- Other functions: `getLastKnownPositionAsync({ maxAge, requiredAccuracy })`, `getHeadingAsync()` and
  `watchHeadingAsync`, `geocodeAsync(address)`, `hasServicesEnabledAsync()` and `getProviderStatusAsync()`.
- `requestBackgroundPermissionsAsync()` asks for "always", but positions while the app is away
  (`startLocationUpdatesAsync`) need Expo's TaskManager, which ASL does not have yet.
- **Platforms:** Android uses its own LocationManager, without Play Services. iOS and macOS use CoreLocation, and a
  Mac has no compass. Windows and Linux have no location.

## Bluetooth Low Energy

`Expo.Ble` is react-native-ble-plx's API, the one React Native apps use for Bluetooth.

```asl compiles
import { Debug } from System.Diagnostics;
import { Promise } from System;
import { BleManager, State } from Expo.Ble;

const manager = new BleManager();

async function connect(id: string): Promise<void>
{
    const connected = await manager.connectToDevice(id, { requestMTU: 185 });
    const device = await connected.discoverAllServicesAndCharacteristics();
    device.monitorCharacteristicForService("180d", "2a37", (error, c) => {
        if (error == null) Debug.log("beat " + c.value);              // values in base64
    });
    await device.writeCharacteristicWithResponseForService("180d", "2a39", "AQI=");
}

function scan(): void
{
    manager.startDeviceScan(["180d"], null, (error, device) => {
        if (error != null || device.name != "Heart") return;
        manager.stopDeviceScan();
        connect(device.id);
    });
}

async function start(): Promise<void>
{
    await manager.requestPermissionsAsync();
    manager.onStateChange(state => { if (state == State.PoweredOn) scan(); }, true);
}

start();
```

- Short UUIDs (`"180d"`) are made whole.
- Devices: `connectToDevice` (`autoConnect`, `requestMTU`, `timeout`), `cancelDeviceConnection`,
  `onDeviceDisconnected`, `devices`, `connectedDevices`.
- Services and values: `servicesForDevice`, `characteristicsForDevice`, read, write with and without a response,
  `monitor...`.
- The link: `readRSSIForDevice` and `requestMTUForDevice` (Android asks for the MTU; iOS settles it itself).
- **Platforms:** Android, iOS and macOS.

## Links: opened by them, opening them

Use `Expo.Linking` to open a URL or handle an incoming link. For example, a host registered for the
`workshop` scheme can receive `workshop://servers?address=play.example.com` and open the specified server.

```asl ui
import { Tag } from React;
import { useEffect, useState } from React.Hooks;
import { Button, Text, View } from React.Native;
import { canOpenURL, createURL, openURL, parse, useURL } from Expo.Linking;
import { Debug } from System.Diagnostics;
import { Promise } from System;

async function share(): Promise<void>
{
    const invite = await createURL("servers", { queryParams: { address: "play.example.com" } });  // workshop://servers?address=...
    Debug.log(invite);
    if (await canOpenURL("discord://")) await openURL("discord://");
}

function App(): Tag
{
    const url = useURL();                          // the start link, then each that comes; null until there is one
    const server = useState("");
    useEffect(() => {
        if (url == null) return;
        const link = parse(url);                   // { scheme, hostname, path, queryParams }
        if (link.hostname == "servers") server.set(link.queryParams.address ?? "");
    }, [url]);
    return <View>
        <Text>{server.value == "" ? "No server" : "Join " + server.value}</Text>
        <Button title="News" onPress={() => openURL("https://example.com/news")} />
        <Button title="Invite" onPress={() => share()} />
    </View>;
}
```

- `getInitialURL()` and `addEventListener("url", e => ...)` are what `useURL` is made of; `Linking.openURL(...)` and the
  rest are there by React Native's names too.
- `openURL` rejects when nothing opens the link; `openSettings()` opens the app's screen in the system's settings.
- `parse` decodes the path and the query (`+` is a space); a link with no `//` (`mailto:`) has no hostname.

`Expo.WebBrowser` is expo-web-browser: a screen in the app's own browser, over the app.

```asl compiles
import { Debug } from System.Diagnostics;
import { Promise } from System;
import { dismissBrowser, openBrowserAsync } from Expo.WebBrowser;

async function help(): Promise<void>
{
    const result = await openBrowserAsync("https://example.com/help", { toolbarColor: "#111111", controlsColor: "#ffffff" });
    Debug.log(result.type);   // "cancel": closed by the person (iOS), "dismiss": by dismissBrowser, "opened" (Android, a computer)
}

help();
```

- **Platforms:** opened by its scheme on Android, iOS (and universal links), macOS, and Windows and Linux once exported
  (the export registers itself the first time it runs). A second copy started by a link hands it to the one running.
  The app's browser is a Custom Tab on Android and a Safari view on iOS; a computer opens the system's browser.
- On iOS another app's scheme answers `canOpenURL` only when `ios.infoPlist.LSApplicationQueriesSchemes` lists it.
