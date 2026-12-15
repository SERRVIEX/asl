// Expo's expo-audio: recording from the microphone (useAudioRecorder, useAudioRecorderState) and playing sounds
// (useAudioPlayer, useAudioPlayerStatus, createAudioPlayer). A recording is a WAV file; a player plays WAV, OGG and MP3
// files (a recording's uri, a path) and the project's own sounds (res://). app.json's plugins must list "expo-audio"
// to record.
//
//     const recorder = useAudioRecorder(RecordingPresets.HIGH_QUALITY);
//     const state = useAudioRecorderState(recorder);          // state.isRecording, state.durationMillis, state.metering
//     await recorder.prepareToRecordAsync(); recorder.record(); ... await recorder.stop();   // recorder.uri
//     const player = useAudioPlayer(recorder.uri);
//     player.play();
module Expo.Audio
{
    import { Bridge, Subscription, PermissionResponse, Permissions } from Expo;
    import { useState, useEffect, useRef } from React.Hooks;
    import { Promise, setInterval, clearInterval } from System;

    /** How a recording is made (Expo's; here every recording is 16-bit WAV at the mixer's rate, metering always on). */
    public type RecordingOptions = {
        /** The file's extension: ".wav". */
        extension?: string,
        /** Samples a second. */
        sampleRate?: int,
        /** 1 mono, 2 stereo. */
        numberOfChannels?: int,
        /** Bits a second, for compressed formats. */
        bitRate?: int,
        /** Whether `metering` is given in the state. */
        isMeteringEnabled?: bool,
    };

    /** A recorder's state. */
    public type RecorderState = {
        /** Whether it is ready to record (prepared). */
        canRecord: bool,
        /** Whether it is recording now. */
        isRecording: bool,
        /** How long it has recorded, pauses left out, in milliseconds. */
        durationMillis: double,
        /** Whether the system's media services restarted (never here). */
        mediaServicesDidReset: bool,
        /** How loud it is now, in dB: 0 the loudest, -160 silence. */
        metering?: double,
        /** The recording's file once stopped, file://. */
        url?: string,
    };

    /** A player's state. */
    public type AudioStatus = {
        /** Where it is, in seconds. */
        currentTime: double,
        /** How long the sound is, in seconds. */
        duration: double,
        /** Whether it plays now. */
        playing: bool,
        /** Whether a sound is loaded. */
        isLoaded: bool,
        /** Whether it starts again at its end. */
        loop: bool,
        /** Whether it reached its end since the status was last read. */
        didJustFinish: bool,
        /** How fast it plays: 1 its own speed. */
        playbackRate: double,
        /** Whether it is muted. */
        mute: bool,
    };

    /** How the app's sound behaves with the system's (taken as the project sets it here). */
    public type AudioMode = {
        /** iOS: plays with the silent switch on. */
        playsInSilentMode?: bool,
        /** iOS: the microphone may record. */
        allowsRecording?: bool,
        /** Keeps playing with the app away. */
        shouldPlayInBackground?: bool,
        /** What other apps' sound does meanwhile. */
        interruptionMode?: string,
    };

    /** Expo's recording presets (Godot records 16-bit WAV at the mixer's rate whatever they say). */
    public static class RecordingPresets
    {
        /** Stereo, 44.1 kHz. */
        public static HIGH_QUALITY: RecordingOptions = { extension: ".wav", sampleRate: 44100, numberOfChannels: 2, bitRate: 128000, isMeteringEnabled: true };

        /** Mono, 44.1 kHz. */
        public static LOW_QUALITY: RecordingOptions = { extension: ".wav", sampleRate: 44100, numberOfChannels: 1, bitRate: 64000, isMeteringEnabled: true };
    }

    // ---- recording ----

    /**
     * A recording from the microphone, made, paused, stopped. Usually made by useAudioRecorder.
     *
     * @example
     * await recorder.prepareToRecordAsync();
     * recorder.record();
     * await recorder.stop();
     * send(recorder.uri);
     */
    public class AudioRecorder
    {
        /** The host's number for it (0 until made). */
        public id: int = 0;

        /** The recording's file once stopped (file://, a WAV); null before. */
        public uri: string = null;

        /** Whether it is recording. */
        public isRecording: bool = false;

        private made: Promise<int>;
        private last: RecorderState = { canRecord: false, isRecording: false, durationMillis: 0.0, mediaServicesDidReset: false };

        /** @param options How it records (RecordingPresets.HIGH_QUALITY). */
        public AudioRecorder(options: RecordingOptions)
        {
            self.made = Bridge.call("audio.recorder.create", { options }).then(id => { const made: int = id; self.id = made; return made; });
        }

        /** How long it has recorded, in seconds (as last read). */
        public currentTime: double { public get { return self.last.durationMillis / 1000.0; } }

        /** @returns True once the microphone is open and it can record. */
        public async function prepareToRecordAsync(): Promise<bool> { return await self.prepareToRecordAsync(null); }

        /**
         * Opens the microphone, ready to record.
         *
         * @param options How it records (taken as the recorder was made).
         * @returns True once it can record.
         */
        public async function prepareToRecordAsync(options: RecordingOptions): Promise<bool>
        {
            const id = await self.made;
            await Bridge.call("audio.recorder.prepare", { id });
            return true;
        }

        /** Starts recording, or goes on after a pause. */
        public function record() { self.isRecording = true; self.made.then(id => { Bridge.send("audio.recorder.record", { id }); return id; }); }

        /** Pauses: `record()` goes on where it stopped. */
        public function pause() { self.isRecording = false; self.made.then(id => { Bridge.send("audio.recorder.pause", { id }); return id; }); }

        /**
         * Stops, and saves what was recorded as a WAV file.
         *
         * @returns True once saved: the file is `uri`.
         */
        public async function stop(): Promise<bool>
        {
            const id = await self.made;
            self.isRecording = false;
            const url = await Bridge.call("audio.recorder.stop", { id });
            self.uri = url;
            return true;
        }

        /** @returns Its state as last read. */
        public function getStatus(): RecorderState { return self.last; }

        /** @returns Its state now (read from the host). */
        public async function readStatus(): Promise<RecorderState>
        {
            const id = await self.made;
            const state: RecorderState = await Bridge.call("audio.recorder.state", { id });
            self.last = state;
            self.isRecording = state.isRecording;
            return state;
        }

        /** Lets it go: the microphone closed. */
        public function remove() { self.made.then(id => { Bridge.send("audio.recorder.remove", { id }); return id; }); }
    }

    /**
     * A recorder for as long as the component is there.
     *
     * @param options How it records (RecordingPresets.HIGH_QUALITY).
     * @returns The recorder, the same each render.
     */
    public function useAudioRecorder(options: RecordingOptions): AudioRecorder
    {
        const recorder = useRef<AudioRecorder>(null);
        if (recorder.value == null) { recorder.value = new AudioRecorder(options); }
        useEffect(() => { const made = recorder.value; return () => { made.remove(); }; }, []);
        return recorder.value;
    }

    /**
     * The recorder's state, read every half second; the component renders with each.
     *
     * @param recorder The recorder.
     * @returns Its state.
     */
    public function useAudioRecorderState(recorder: AudioRecorder): RecorderState { return useAudioRecorderState(recorder, 500); }

    /**
     * The recorder's state, read every `interval`; the component renders with each.
     *
     * @param recorder The recorder.
     * @param interval Milliseconds between readings.
     * @returns Its state: isRecording, durationMillis, metering.
     */
    public function useAudioRecorderState(recorder: AudioRecorder, interval: int): RecorderState
    {
        const state = useState<RecorderState>(recorder.getStatus());
        useEffect(() => {
            const timer = setInterval(() => { recorder.readStatus().then(s => { state.set(s); return s; }); }, interval);
            return () => { clearInterval(timer); };
        }, [recorder, interval]);
        return state.value;
    }

    // ---- playing ----

    /**
     * A sound played: a file (file:// or a path: WAV, OGG, MP3) or the project's own (res://). Usually made by
     * useAudioPlayer.
     *
     * @example
     * const player = useAudioPlayer("res://sounds/click.ogg");
     * player.volume = 0.5;
     * player.play();
     */
    public class AudioPlayer
    {
        /** The host's number for it (0 until made). */
        public id: int = 0;

        private made: Promise<int>;
        private last: AudioStatus = { currentTime: 0.0, duration: 0.0, playing: false, isLoaded: false, loop: false, didJustFinish: false, playbackRate: 1.0, mute: false };
        private _volume: double = 1.0;
        private _loop: bool = false;
        private _muted: bool = false;
        private _rate: double = 1.0;

        /** @param source What it plays: a file:// URL, a path, or res://; null for nothing yet. */
        public AudioPlayer(source: string)
        {
            self.made = Bridge.call("audio.player.create", { source }).then(id => { const made: int = id; self.id = made; return made; });
        }

        /** Whether it plays (as last read). */
        public playing: bool { public get { return self.last.playing; } }

        /** Where it is, in seconds (as last read). */
        public currentTime: double { public get { return self.last.currentTime; } }

        /** How long the sound is, in seconds (as last read). */
        public duration: double { public get { return self.last.duration; } }

        /** Whether a sound is loaded (as last read). */
        public isLoaded: bool { public get { return self.last.isLoaded; } }

        /** How loud, 0 to 1. */
        public volume: double
        {
            public get { return self._volume; }
            public set { self._volume = value; self.tell({ volume: value }); }
        }

        /** Whether it starts again at its end. */
        public loop: bool
        {
            public get { return self._loop; }
            public set { self._loop = value; self.tell({ loop: value }); }
        }

        /** Whether it is silent. */
        public muted: bool
        {
            public get { return self._muted; }
            public set { self._muted = value; self.tell({ muted: value }); }
        }

        /** How fast it plays: 1 its own speed, 2 twice as fast (the pitch follows). */
        public playbackRate: double
        {
            public get { return self._rate; }
            public set { self._rate = value; self.tell({ playbackRate: value }); }
        }

        /** Plays, or goes on after a pause. */
        public function play() { self.tell({ action: "play" }); }

        /** Pauses: `play()` goes on where it stopped. */
        public function pause() { self.tell({ action: "pause" }); }

        /**
         * Goes to a place in the sound.
         *
         * @param seconds Where, from its start.
         * @returns True.
         */
        public function seekTo(seconds: double): Promise<bool> { self.tell({ action: "seek", seconds }); return Promise.resolve(true); }

        /**
         * Plays another sound instead.
         *
         * @param source A file:// URL, a path, or res://.
         */
        public function replace(source: string) { self.tell({ action: "replace", source }); }

        /** Lets it go: it stops. */
        public function remove() { self.made.then(id => { Bridge.send("audio.player.remove", { id }); return id; }); }

        /** @returns Its status now (read from the host). */
        public async function readStatus(): Promise<AudioStatus>
        {
            const id = await self.made;
            const status: AudioStatus = await Bridge.call("audio.player.status", { id });
            self.last = status;
            return status;
        }

        /** @returns Its status as last read. */
        public function currentStatus(): AudioStatus { return self.last; }

        private function tell(change: any)
        {
            self.made.then(id => { Bridge.send("audio.player.set", { ...change, id }); return id; });
        }
    }

    /**
     * A player for as long as the component is there; a new source replaces what it plays.
     *
     * @param source What it plays: a file:// URL, a path, or res://.
     * @returns The player, the same each render.
     */
    public function useAudioPlayer(source: string): AudioPlayer
    {
        const player = useRef<AudioPlayer>(null);
        if (player.value == null) { player.value = new AudioPlayer(source); }
        useEffect(() => { const made = player.value; return () => { made.remove(); }; }, []);
        useEffect(() => { player.value.replace(source); }, [source]);
        return player.value;
    }

    /**
     * A player of its own, outside components. Let it go with `remove()`.
     *
     * @param source What it plays.
     * @returns The player.
     */
    public function createAudioPlayer(source: string): AudioPlayer { return new AudioPlayer(source); }

    /**
     * The player's status, read every half second; the component renders with each.
     *
     * @param player The player.
     * @returns Its status: playing, currentTime, duration, didJustFinish.
     */
    public function useAudioPlayerStatus(player: AudioPlayer): AudioStatus
    {
        const status = useState<AudioStatus>(player.currentStatus());
        useEffect(() => {
            const timer = setInterval(() => { player.readStatus().then(s => { status.set(s); return s; }); }, 500);
            return () => { clearInterval(timer); };
        }, [player]);
        return status.value;
    }

    // ---- permissions and the mode ----

    /** @returns The microphone's permission. */
    public function getRecordingPermissionsAsync(): Promise<PermissionResponse> { return Permissions.get("microphone"); }

    /** @returns The microphone's permission once the person chose. */
    public function requestRecordingPermissionsAsync(): Promise<PermissionResponse> { return Permissions.request("microphone", null); }

    /**
     * How the app's sound behaves with the system's. Taken as the project sets it (iOS's session is Play and Record once
     * app.json lists expo-audio).
     *
     * @param mode The mode asked for.
     * @returns True.
     */
    public function setAudioModeAsync(mode: AudioMode): Promise<bool> { return Promise.resolve(true); }

    /**
     * Whether the app's sound is active. Always is here.
     *
     * @param active Whether it should be.
     * @returns True.
     */
    public function setIsAudioActiveAsync(active: bool): Promise<bool> { return Promise.resolve(true); }

    /** Expo's AudioModule: the permissions and the mode, by its name. */
    public static class AudioModule
    {
        /** @returns The microphone's permission. */
        public static function getRecordingPermissionsAsync(): Promise<PermissionResponse> { return Permissions.get("microphone"); }

        /** @returns The microphone's permission once the person chose. */
        public static function requestRecordingPermissionsAsync(): Promise<PermissionResponse> { return Permissions.request("microphone", null); }

        /**
         * @param mode The mode asked for.
         * @returns True.
         */
        public static function setAudioModeAsync(mode: AudioMode): Promise<bool> { return Promise.resolve(true); }
    }
}
