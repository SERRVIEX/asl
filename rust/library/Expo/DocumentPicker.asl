// Expo's expo-document-picker: files the person chose (Android's file browser, iOS's Files, the open dialog on a
// computer), each copied into the app's cache.
//
//     const result = await getDocumentAsync({ type: ["application/json", "image/*"], multiple: false });
//     if (!result.canceled) { load(result.assets[0].uri); }
module Expo.DocumentPicker
{
    import { Bridge } from Expo;
    import { Promise } from System;

    /**
     * What may be picked.
     *
     * `type` is one MIME type or a list ("*\/*" anything, "image/*", "application/pdf"); `multiple` lets several be
     * picked. `copyToCacheDirectory` is always true here: the file is the app's once picked.
     */
    public type DocumentPickerOptions = {
        /**
         * What may be picked: a MIME type ("image/*", "application/pdf") or a list of them; any file when not given.
         */
        type?,
        /** Several files may be picked. */
        multiple?: bool,
        /** Copied into the app's cache (always here: the copy is what the app may read). */
        copyToCacheDirectory?: bool,
    };

    /** A file picked: its `uri` (file://, in the app's cache), `name`, `size` in bytes, `mimeType`, `lastModified` (Unix ms). */
    public type DocumentPickerAsset = {
        /** Where it is: a file:// uri in the app's cache. */
        uri: string,
        /** Its file name. */
        name: string,
        /** Its size in bytes. */
        size?: double,
        /** Its MIME type. */
        mimeType?: string,
        /** When it was last changed, in Unix milliseconds. */
        lastModified?: double,
    };

    /** What the person did: `canceled`, or the files picked in `assets`. */
    public type DocumentPickerResult = {
        /** Whether the person closed the picker without picking. */
        canceled: bool,
        /** What was picked. */
        assets?: DocumentPickerAsset[],
    };

    /**
     * Opens the system's document picker for any file.
     *
     * @returns The files picked, or `canceled`.
     */
    public function getDocumentAsync(): Promise<DocumentPickerResult> { return getDocumentAsync({}); }

    /**
     * Opens the system's document picker.
     *
     * @param options What may be picked: its types, and whether several.
     * @returns The files picked (copied into the app's cache), or `canceled`.
     * @example
     * const result = await getDocumentAsync({ type: "application/json" });
     * if (!result.canceled) { const text = await readAsStringAsync(result.assets[0].uri); }
     */
    public async function getDocumentAsync(options: DocumentPickerOptions): Promise<DocumentPickerResult>
    {
        const result: DocumentPickerResult = await Bridge.call("picker.documents", { type: options.type ?? "*/*", multiple: options.multiple ?? false });
        return result;
    }
}
