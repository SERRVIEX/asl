# Tailwind: utility classes

ASL's UI has Tailwind CSS: the same class names, the same default theme, the same variants, resolved to styles as
NativeWind and twrnc resolve them for React Native. Every component of `React.Native` takes them as `className`.

```asl ui
import { Tag } from React;
import { Pressable, Text, View } from React.Native;

type CardProps = { title: string, onOpen: () => void, closed?: bool };

function Card({ title, onOpen, closed = false }: CardProps): Tag
{
    return <View className="rounded-2xl bg-white p-4 shadow-lg dark:bg-zinc-800">
        <Text className="text-lg font-semibold text-slate-900 dark:text-white">{title}</Text>
        <Pressable className="mt-3 rounded-full bg-blue-500 px-5 py-2 active:bg-blue-700 disabled:opacity-50"
            disabled={closed} onPress={onOpen}>
            <Text className="text-center font-medium text-white">Open</Text>
        </Pressable>
    </View>;
}

function App(): Tag
{
    return <View className="flex-1 items-center justify-center gap-4 bg-slate-100 p-6">
        <Card title="Bag" onOpen={() => { }} />
        <Card title="Chest" onOpen={() => { }} closed={true} />
    </View>;
}
```

`style` given beside `className` wins over it, as a later class wins over an earlier one.

## What there is

- **Layout**: `block` `flex` `grid` `hidden`, `relative` `absolute` `fixed`, `inset-*` `top-*`..., `z-*`, `overflow-*`,
  `visible` `invisible`, `aspect-*`, `object-*`, `container`.
- **Flex and grid**: `flex-row` `flex-col` `flex-wrap`, `flex-1` `flex-auto` `flex-none`, `grow` `shrink`, `basis-*`,
  `items-*` `justify-*` `content-*` `self-*` `place-*`, `gap-*` (and `space-x-*`/`space-y-*` as gaps),
  `grid-cols-*` `col-span-*` `col-start-*` `grid-rows-*` `grid-flow-*` `auto-cols-*`, `order-*`.
- **Spacing and sizing**: `p-*` `px-*` `pt-*`..., `m-*` (negative too: `-mt-2`), `w-*` `h-*` `size-*` `min-w-*`
  `max-w-*` with steps of 4 px (`p-4` is 16), fractions (`w-1/2`), `full`, `screen`, `auto`, `min` `max` `fit`.
- **Type**: `text-xs` ... `text-9xl` (with `/` a line height: `text-sm/6`), `font-*` weights and families,
  `leading-*`, `tracking-*`, `italic`, `uppercase`..., `underline` `line-through`, `decoration-*`, `truncate`,
  `line-clamp-*`, `whitespace-*`, `break-*`, `text-left`..., `tabular-nums`....
- **Colour**: the whole palette (`slate` ... `rose`, 50 to 950, `black` `white` `transparent` `current`) for `bg-*`,
  `text-*`, `border-*`, `outline-*`, `ring-*`, `shadow-*`, `decoration-*`, `caret-*`, `accent-*`, with an opacity:
  `bg-black/50`.
- **Borders and effects**: `border` `border-2` `border-t-4`, `border-dashed`, `rounded-*` (per side and corner),
  `outline-*`, `ring-*` `ring-offset-*`, `shadow-sm` ... `shadow-2xl` `shadow-inner`, `opacity-*`, `blur-*`,
  `backdrop-blur-*` (the frosted panel).
- **Transforms**: `scale-*` `rotate-*` `translate-x-*` `skew-*` `origin-*`.
- **Interactivity**: `cursor-*`, `pointer-events-none`, `select-none`.
- **Arbitrary values**: `w-[37px]`, `bg-[#1a2b3c]`, `text-[13px]`, `grid-cols-[1fr_2fr]` (an underscore is a space),
  and properties: `[aspect-ratio:3/2]`.

Use `LinearGradient` for gradients and a view’s `enter`, `exit` and `animate` props for motion. The library omits
blend modes and selectors for other elements (`group-*`, `peer-*`, `divide-*`, `first:`).
`Tailwind.check("...")` lists unrecognized classes.

## Variants

| Variant | Holds |
|---|---|
| `hover:` `active:` (`pressed:`) `focus:` `disabled:` | on a `Pressable`: its hover, pressed and focused looks, applied by the host without rendering the component again; `disabled:` while `disabled` |
| `sm:` `md:` `lg:` `xl:` `2xl:`, `max-md:`, `min-[900px]:` | the window at least (or below) that wide: 640, 768, 1024, 1280, 1536 px |
| `portrait:` `landscape:` | the window upright or sideways |
| `dark:` `light:` | the colour scheme (the system's, or `Appearance.setColorScheme`) |
| `ios:` `android:` `windows:` `macos:` `linux:` `web:` `native:` | the platform (`native:` a phone) |
| `motion-reduce:` `motion-safe:` | the system asking for less motion |

The classes are resolved as a component renders. A component whose classes have screen, orientation or `dark:`
variants calls `useTailwind()` so it renders again when the window crosses a screen, turns, or the scheme changes:

```asl ui
import { Tag } from React;
import { Text, View } from React.Native;
import { useTailwind } from Tailwind.Hooks;

function Shop(): Tag
{
    const tw = useTailwind();           // renders again when the window crosses a screen, turns, or the scheme changes
    return <View className="flex-col gap-2 md:flex-row md:gap-6 portrait:p-2 landscape:p-6">
        <Text className="text-base md:text-xl dark:text-white">Seeds</Text>
        <Text className="text-base md:text-xl dark:text-white">Tools</Text>
    </View>;
}

function App(): Tag
{
    return <Shop />;
}
```

## As a style, and the theme

`tw(classes)` (from `Tailwind`) is the same as a style object, for a prop that takes one; `Tailwind.styles(classes)`
gives each state's too (`style`, `hoverStyle`, `pressedStyle`, `focusedStyle`, `disabledStyle`). `Tailwind.color("blue-500")`
is a theme colour as CSS.

The theme is tailwind.config.js's: `theme.extend` adds to Tailwind's, `theme` replaces a scale.

```asl ui
import { Tag } from React;
import { Text, View } from React.Native;
import { Tailwind, tw } from Tailwind;

Tailwind.configure({ theme: { extend: {
    colors: { brand: { "500": "#4a8", "600": "#397" }, ink: "#101010" },
    spacing: { "18": 72 },
    fontFamily: { display: "Jersey10" },
} } });

function App(): Tag
{
    return <View className="bg-brand-500 p-18">
        <Text className="font-display text-ink">Workshop</Text>
        <Text style={tw("mt-2 text-sm text-white/80")}>{Tailwind.color("brand-600")}</Text>
    </View>;
}
```

Sizes are CSS pixels, as everywhere in the UI (a step is 4 px, `text-base` 16).
