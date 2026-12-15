// React Native's and React's props, read with TypeScript's own checker from their .d.ts: every prop of every
// component (inherited ones too), its type as TypeScript writes it, whether it is optional, and its doc. What
// ASL's React.Native and React's Html are checked against (Tests/Reference/*.json).
//
//   node props.mjs <a node_modules with react-native, @types/react and typescript> <out folder>
import { createRequire } from "module";
import fs from "fs";
import path from "path";

const modules = path.resolve(process.argv[2]);
const out = path.resolve(process.argv[3]);
const require = createRequire(path.join(modules, "typescript", "package.json"));
const ts = require("typescript");

// What is read, and the props types read from it
const sets = {
    "react-native": {
        imports: `import type * as RN from "react-native";`,
        types: {
            View: "RN.ViewProps", Text: "RN.TextProps", Pressable: "RN.PressableProps", TouchableOpacity: "RN.TouchableOpacityProps",
            TouchableHighlight: "RN.TouchableHighlightProps", TouchableWithoutFeedback: "RN.TouchableWithoutFeedbackProps",
            Button: "RN.ButtonProps", Modal: "RN.ModalProps", ScrollView: "RN.ScrollViewProps", FlatList: "RN.FlatListProps<any>",
            SectionList: "RN.SectionListProps<any, any>", TextInput: "RN.TextInputProps", Switch: "RN.SwitchProps", Image: "RN.ImageProps",
            ImageBackground: "RN.ImageBackgroundProps", ActivityIndicator: "RN.ActivityIndicatorProps", RefreshControl: "RN.RefreshControlProps",
            KeyboardAvoidingView: "RN.KeyboardAvoidingViewProps", SafeAreaView: "RN.ViewProps",
        },
        // The event types, their members as they are
        events: ["RN.GestureResponderEvent", "RN.LayoutChangeEvent", "RN.NativeSyntheticEvent<RN.NativeScrollEvent>", "RN.NativeTouchEvent",
            "RN.NativeScrollEvent", "RN.PointerEvent", "RN.MouseEvent", "RN.NativePointerEvent", "RN.NativeMouseEvent", "RN.TargetedEvent",
            "RN.NativeSyntheticEvent<RN.TargetedEvent>", "RN.LayoutRectangle", "RN.TextLayoutEventData", "RN.TextInputChangeEventData",
            "RN.TextInputKeyPressEventData", "RN.TextInputSelectionChangeEventData", "RN.TextInputFocusEventData",
            "RN.TextInputEndEditingEventData", "RN.TextInputSubmitEditingEventData", "RN.TextInputContentSizeChangeEventData",
            "RN.TextInputScrollEventData", "RN.ImageLoadEventData", "RN.ImageErrorEventData", "RN.ImageProgressEventDataIOS",
            "RN.AccessibilityActionEvent", "RN.SwitchChangeEventData", "RN.PressableStateCallbackType", "RN.Insets",
            "RN.ListRenderItemInfo<any>", "RN.ViewToken<any>"],
    },
    "react-dom": {
        imports: `import type * as React from "react";`,
        types: { div: "React.HTMLAttributes<HTMLDivElement>", DOMAttributes: "React.DOMAttributes<HTMLElement>",
            input: "React.InputHTMLAttributes<HTMLInputElement>", img: "React.ImgHTMLAttributes<HTMLImageElement>",
            button: "React.ButtonHTMLAttributes<HTMLButtonElement>", a: "React.AnchorHTMLAttributes<HTMLAnchorElement>",
            textarea: "React.TextareaHTMLAttributes<HTMLTextAreaElement>", select: "React.SelectHTMLAttributes<HTMLSelectElement>",
            form: "React.FormHTMLAttributes<HTMLFormElement>", label: "React.LabelHTMLAttributes<HTMLLabelElement>" },
        events: ["React.SyntheticEvent<Element, Event>", "React.BaseSyntheticEvent", "React.MouseEvent<Element>", "React.PointerEvent<Element>",
            "React.KeyboardEvent<Element>", "React.FocusEvent<Element>", "React.ChangeEvent<HTMLInputElement>", "React.WheelEvent<Element>",
            "React.TouchEvent<Element>", "React.DragEvent<Element>", "React.UIEvent<Element>", "React.FormEvent<Element>",
            "React.ClipboardEvent<Element>", "React.CompositionEvent<Element>", "React.AnimationEvent<Element>",
            "React.TransitionEvent<Element>", "React.Touch", "React.TouchList"],
    },
};

const scratch = path.join(modules, ".asl-reference");
fs.mkdirSync(scratch, { recursive: true });
fs.mkdirSync(out, { recursive: true });

function docOf(symbol, checker)
{
    return ts.displayPartsToString(symbol.getDocumentationComment(checker)).replace(/\s+/g, " ").trim();
}

function membersOf(checker, type, at)
{
    const members = [];
    for (const symbol of checker.getPropertiesOfType(type))
    {
        const declared = symbol.declarations?.[0];
        const its = checker.getTypeOfSymbolAtLocation(symbol, at);
        const from = declared ? path.relative(modules, declared.getSourceFile().fileName) : "";
        members.push({
            name: symbol.name,
            type: checker.typeToString(checker.getNonNullableType(its), at, ts.TypeFormatFlags.NoTruncation | ts.TypeFormatFlags.UseFullyQualifiedType)
                .replace(/import\("[^"]+"\)\./g, ""),
            optional: (symbol.flags & ts.SymbolFlags.Optional) != 0,
            from,
            doc: docOf(symbol, checker),
        });
    }
    return members.sort((a, b) => a.name.localeCompare(b.name));
}

for (const [name, set] of Object.entries(sets))
{
    const lines = [set.imports];
    const all = { ...set.types };
    set.events.forEach((e, i) => all["event" + i] = e);
    for (const [key, type] of Object.entries(all)) { lines.push(`export type T_${key.replace(/\W/g, "_")} = ${type};`); }
    const file = path.join(scratch, name + ".ts");
    fs.writeFileSync(file, lines.join("\n"));
    const program = ts.createProgram([file], { strict: true, jsx: ts.JsxEmit.ReactJSX, moduleResolution: ts.ModuleResolutionKind.Bundler,
        module: ts.ModuleKind.ESNext, target: ts.ScriptTarget.ESNext, skipLibCheck: true, types: [], typeRoots: [path.join(modules, "@types")] });
    const checker = program.getTypeChecker();
    const source = program.getSourceFile(file);
    const found = new Map();
    for (const statement of source.statements)
    {
        if (!ts.isTypeAliasDeclaration(statement)) { continue; }
        found.set(statement.name.text.substring(2), checker.getTypeAtLocation(statement.name));
    }
    const result = { source: name, components: {}, events: {} };
    for (const key of Object.keys(set.types)) { result.components[key] = membersOf(checker, found.get(key.replace(/\W/g, "_")), source); }
    set.events.forEach((e, i) => result.events[e.replace(/^(RN|React)\./, "")] = membersOf(checker, found.get("event" + i), source));
    const problems = ts.getPreEmitDiagnostics(program).map(d => ts.flattenDiagnosticMessageText(d.messageText, "\n"));
    if (problems.length > 0) { console.error(name, problems.slice(0, 10)); }
    fs.writeFileSync(path.join(out, name + ".json"), JSON.stringify(result, null, 1));
    console.log(name, Object.entries(result.components).map(([k, v]) => `${k}:${v.length}`).join(" "));
}
fs.rmSync(scratch, { recursive: true, force: true });
