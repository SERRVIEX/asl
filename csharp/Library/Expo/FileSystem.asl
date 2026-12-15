// Expo's expo-file-system (its long-standing API, expo-file-system/legacy): the app's documents (kept) and cache (the
// system may clear it) as file:// URLs, files read and written as UTF-8 or base64, copied, moved, deleted, folders made
// and listed, files downloaded and uploaded. Only the app's own folders: a picked photo (in the cache) is one.
// Downloads and uploads go only where a script's fetch may (the host's approved domains).
//
//     await writeAsStringAsync(documentDirectory + "save.json", JSON.stringify(save));
//     const text = await readAsStringAsync(documentDirectory + "save.json");
//     const sent = await uploadAsync("https://api.example.com/avatar", photo.uri,
//         { httpMethod: "POST", uploadType: FileSystemUploadType.MULTIPART, fieldName: "avatar", headers: { Authorization: token } });
module Expo.FileSystem
{
    import { Bridge } from Expo;
    import { Promise } from System;

    /** The app's documents, kept until the app is removed: a file:// URL ending in "/". Set by the host as the script starts. */
    public documentDirectory: string = null;

    /** The app's cache, which the system may clear when space is short: a file:// URL ending in "/". */
    public cacheDirectory: string = null;

    /** The app's own bundled files: none (a Godot game's files are packed), so null. */
    public bundleDirectory: string = null;

    /**
     * The app's folders, from the host as the script starts. Not for apps.
     *
     * @param document The documents' file:// URL.
     * @param cache The cache's file:// URL.
     */
    public function setDirectories(document: string, cache: string)
    {
        documentDirectory = document;
        cacheDirectory = cache;
    }

    /** How a file's text is read and written. */
    public static class EncodingType
    {
        /** As text. */
        public static UTF8 = "utf8";

        /** As bytes, in base64. */
        public static Base64 = "base64";
    }

    /** How `uploadAsync` sends the file. */
    public static class FileSystemUploadType
    {
        /** The file as the request's body. */
        public static BINARY_CONTENT = 0;

        /** A multipart form: the file as the field `fieldName`, beside the `parameters`. */
        public static MULTIPART = 1;
    }

    /** Expo's session types (kept for its API; transfers here run while the app runs). */
    public static class FileSystemSessionType
    {
        /** In the background (Expo's; here as FOREGROUND). */
        public static BACKGROUND = 0;

        /** While the app runs. */
        public static FOREGROUND = 1;
    }

    /** What a path is: whether it `exists`, `isDirectory`, its `size` in bytes, `modificationTime` (Unix seconds), `md5` when asked. */
    public type FileInfo = {
        /** Whether there is something there. */
        exists: bool,
        /** Its file:// uri. */
        uri: string,
        /** Whether it is a directory. */
        isDirectory: bool,
        /** Its size in bytes. */
        size?: double,
        /** When it was last changed, in Unix seconds. */
        modificationTime?: double,
        /** Its MD5, when asked for. */
        md5?: string,
    };

    /** How a file is read: `encoding` (utf8 or base64), and for base64 `position` and `length` in bytes. */
    public type ReadingOptions = {
        /** "utf8" (the default) or "base64". */
        encoding?: string,
        /** With base64: from which byte. */
        position?: double,
        /** With base64: how many bytes. */
        length?: double,
    };

    /** How a file is written: `encoding` (utf8 or base64), and `append` to add to its end. */
    public type WritingOptions = {
        /** "utf8" (the default) or "base64" (the text is base64, written as its bytes). */
        encoding?: string,
        /** Added at the end instead of replacing the file. */
        append?: bool,
    };

    /** Where from and where to. */
    public type RelocatingOptions = {
        /** The file:// uri it is now. */
        from: string,
        /** The file:// uri it goes to. */
        to: string,
    };

    /** A download's `headers`, and `md5` to have the file's hash given back. */
    public type DownloadOptions = {
        /** Request headers: `{ Authorization: "Bearer ..." }`. */
        headers?,
        /** The file's MD5 in the result. */
        md5?: bool,
        /** Expo's; taken, not used. */
        cache?: bool,
        /** Expo's (FileSystemSessionType); transfers run while the app runs. */
        sessionType?: int,
    };

    /** A download done: the file's `uri`, the HTTP `status` and `headers`, its `mimeType`, and its `md5` when asked. */
    public type DownloadResult = {
        /** Where it was saved. */
        uri: string,
        /** The HTTP status. */
        status: int,
        /** The response's headers. */
        headers,
        /** The response's MIME type. */
        mimeType?: string,
        /** The file's MD5, when asked for. */
        md5?: string,
    };

    /**
     * How a file is uploaded: `httpMethod` ("POST" by default), `uploadType` (the file as the body, or a multipart form),
     * `fieldName` (the form's file field), `mimeType`, `headers`, and `parameters` (the form's other fields).
     */
    public type UploadOptions = {
        /** "POST" (the default), "PUT" or "PATCH". */
        httpMethod?: string,
        /** FileSystemUploadType: BINARY_CONTENT (the file as the body, the default) or MULTIPART (a form). */
        uploadType?: int,
        /** With MULTIPART: the form's file field ("file"). */
        fieldName?: string,
        /** The file's MIME type (from its extension when not given). */
        mimeType?: string,
        /** Request headers. */
        headers?,
        /** With MULTIPART: the form's other fields, `{ name: value }`. */
        parameters?,
        /** Expo's (FileSystemSessionType); taken, not used. */
        sessionType?: int,
    };

    /** An upload done: the HTTP `status`, `headers`, the response's `body` as text, and its `mimeType`. */
    public type UploadResult = {
        /** The HTTP status. */
        status: int,
        /** The response's headers. */
        headers,
        /** The response's body, as text. */
        body: string,
        /** The response's MIME type. */
        mimeType?: string,
    };

    /**
     * What a path is.
     *
     * @param fileUri The file or folder, file:// (in the app's folders).
     * @returns Whether it exists, whether it is a folder, its size and when it changed.
     */
    public async function getInfoAsync(fileUri: string): Promise<FileInfo> { return await getInfoAsync(fileUri, {}); }

    /**
     * What a path is, with the file's MD5 when asked.
     *
     * @param fileUri The file or folder, file:// (in the app's folders).
     * @param options `md5`: its hash too.
     * @returns Whether it exists, whether it is a folder, its size, when it changed, and its hash.
     */
    public async function getInfoAsync(fileUri: string, options: { md5?: bool, size?: bool }): Promise<FileInfo>
    {
        const info: FileInfo = await Bridge.call("files.getInfo", { uri: fileUri, md5: options.md5 ?? false });
        return info;
    }

    /**
     * A file's text.
     *
     * @param fileUri The file, file:// (in the app's folders).
     * @returns Its text, read as UTF-8.
     * @throws InvalidOperationException When it does not exist.
     */
    public async function readAsStringAsync(fileUri: string): Promise<string> { return await readAsStringAsync(fileUri, {}); }

    /**
     * A file's text, or its bytes in base64.
     *
     * @param fileUri The file, file:// (in the app's folders).
     * @param options `encoding` (utf8 or base64); for base64 `position` and `length` to read part of it.
     * @returns Its text, or its bytes in base64.
     * @throws InvalidOperationException When it does not exist.
     * @example
     * const save = JSON.parse(await readAsStringAsync(documentDirectory + "save.json"));
     */
    public async function readAsStringAsync(fileUri: string, options: ReadingOptions): Promise<string>
    {
        const text: string = await Bridge.call("files.readAsString", { uri: fileUri, encoding: options.encoding ?? "utf8", position: options.position, length: options.length });
        return text;
    }

    /**
     * Writes text to a file, making it (and its folders) when needed, replacing what it held.
     *
     * @param fileUri The file, file:// (in the app's folders).
     * @param contents The text.
     * @returns True once written.
     */
    public async function writeAsStringAsync(fileUri: string, contents: string): Promise<bool> { return await writeAsStringAsync(fileUri, contents, {}); }

    /**
     * Writes text, or base64 bytes, to a file.
     *
     * @param fileUri The file, file:// (in the app's folders).
     * @param contents The text, or the bytes in base64.
     * @param options `encoding` (utf8 or base64), and `append` to add to its end.
     * @returns True once written.
     * @example
     * await writeAsStringAsync(documentDirectory + "save.json", JSON.stringify(save));
     */
    public async function writeAsStringAsync(fileUri: string, contents: string, options: WritingOptions): Promise<bool>
    {
        await Bridge.call("files.writeAsString", { uri: fileUri, contents, encoding: options.encoding ?? "utf8", append: options.append ?? false });
        return true;
    }

    /**
     * Deletes a file, or a folder with everything in it.
     *
     * @param fileUri The file or folder, file://.
     * @returns True once deleted.
     * @throws InvalidOperationException When it does not exist.
     */
    public async function deleteAsync(fileUri: string): Promise<bool> { return await deleteAsync(fileUri, {}); }

    /**
     * Deletes a file, or a folder with everything in it.
     *
     * @param fileUri The file or folder, file://.
     * @param options `idempotent`: no error when it is not there.
     * @returns True once deleted.
     */
    public async function deleteAsync(fileUri: string, options: { idempotent?: bool }): Promise<bool>
    {
        await Bridge.call("files.delete", { uri: fileUri, idempotent: options.idempotent ?? false });
        return true;
    }

    /**
     * Moves a file or a folder.
     *
     * @param options `from` and `to`, file:// URLs.
     * @returns True once moved.
     */
    public async function moveAsync(options: RelocatingOptions): Promise<bool>
    {
        await Bridge.call("files.move", { from: options.from, to: options.to });
        return true;
    }

    /**
     * Copies a file or a folder.
     *
     * @param options `from` and `to`, file:// URLs.
     * @returns True once copied.
     * @example
     * await copyAsync({ from: photo.uri, to: documentDirectory + "avatar.jpg" });
     */
    public async function copyAsync(options: RelocatingOptions): Promise<bool>
    {
        await Bridge.call("files.copy", { from: options.from, to: options.to });
        return true;
    }

    /**
     * Makes a folder; its parent must exist.
     *
     * @param fileUri The folder, file://.
     * @returns True once made.
     */
    public async function makeDirectoryAsync(fileUri: string): Promise<bool> { return await makeDirectoryAsync(fileUri, {}); }

    /**
     * Makes a folder.
     *
     * @param fileUri The folder, file://.
     * @param options `intermediates`: the folders above it made too.
     * @returns True once made.
     */
    public async function makeDirectoryAsync(fileUri: string, options: { intermediates?: bool }): Promise<bool>
    {
        await Bridge.call("files.makeDirectory", { uri: fileUri, intermediates: options.intermediates ?? false });
        return true;
    }

    /**
     * The names in a folder.
     *
     * @param fileUri The folder, file://.
     * @returns Its files' and folders' names.
     */
    public async function readDirectoryAsync(fileUri: string): Promise<string[]>
    {
        const names: string[] = await Bridge.call("files.readDirectory", { uri: fileUri });
        return names;
    }

    /**
     * Downloads a file.
     *
     * @param uri The address (http or https, an approved domain).
     * @param fileUri Where it is saved, file://.
     * @returns The file's uri, the HTTP status and headers.
     */
    public async function downloadAsync(uri: string, fileUri: string): Promise<DownloadResult> { return await downloadAsync(uri, fileUri, {}); }

    /**
     * Downloads a file.
     *
     * @param uri The address (http or https, an approved domain).
     * @param fileUri Where it is saved, file://.
     * @param options The request's `headers`; `md5` for the file's hash.
     * @returns The file's uri, the HTTP status and headers, and its hash when asked.
     * @throws InvalidOperationException When the address is not approved, or the download failed.
     */
    public async function downloadAsync(uri: string, fileUri: string, options: DownloadOptions): Promise<DownloadResult>
    {
        const result: DownloadResult = await Bridge.call("files.download", { url: uri, fileUri, headers: options.headers, md5: options.md5 ?? false });
        return result;
    }

    /**
     * Uploads a file as the request's body (POST).
     *
     * @param url The address (http or https, an approved domain).
     * @param fileUri The file, file://.
     * @returns The HTTP status, headers and body.
     */
    public async function uploadAsync(url: string, fileUri: string): Promise<UploadResult> { return await uploadAsync(url, fileUri, {}); }

    /**
     * Uploads a file: as the request's body, or as a field of a multipart form.
     *
     * @param url The address (http or https, an approved domain).
     * @param fileUri The file, file://.
     * @param options The method, how it is sent (`uploadType`), the form's `fieldName` and other `parameters`, `headers`, `mimeType`.
     * @returns The HTTP status, headers and the response's body as text.
     * @throws InvalidOperationException When the address is not approved, or the upload failed.
     * @example
     * const sent = await uploadAsync("https://api.example.com/avatar", photo.uri,
     *     { uploadType: FileSystemUploadType.MULTIPART, fieldName: "avatar", headers: { Authorization: token } });
     */
    public async function uploadAsync(url: string, fileUri: string, options: UploadOptions): Promise<UploadResult>
    {
        const result: UploadResult = await Bridge.call("files.upload", {
            url, fileUri, httpMethod: options.httpMethod ?? "POST", uploadType: options.uploadType ?? FileSystemUploadType.BINARY_CONTENT,
            fieldName: options.fieldName, mimeType: options.mimeType, headers: options.headers, parameters: options.parameters,
        });
        return result;
    }

    /**
     * The space left on the device.
     *
     * @returns Free bytes.
     */
    public async function getFreeDiskStorageAsync(): Promise<double>
    {
        const free: double = await Bridge.call("files.freeDiskStorage", null);
        return free;
    }

    /**
     * The device's whole storage.
     *
     * @returns Total bytes.
     */
    public async function getTotalDiskCapacityAsync(): Promise<double>
    {
        const total: double = await Bridge.call("files.totalDiskCapacity", null);
        return total;
    }
}
