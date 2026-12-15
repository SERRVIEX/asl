# Tailwind

`Tailwind` is Tailwind CSS written again in ASL: its utility classes (`p-4`, `bg-blue-500/50`, `rounded-xl`,
`md:flex-row`, `active:bg-blue-700`, arbitrary values like `w-[37px]`), their variants, and its default theme — the
colour palette, the spacing scale, the font sizes, weights, line heights and letter spacing, the radii, shadows, blurs,
maximum widths and screens — as `tailwind.config.js` has them, with its `theme` and `theme.extend`. The classes are
resolved to style objects for ASL's React Native components (as twrnc and NativeWind resolve them for React Native)
rather than to a CSS file. It is modified to fit ASL and Frame, but it is Tailwind's design, and the credit for it
belongs to Tailwind's authors.

Tailwind CSS is licensed under the MIT licence below.

---

MIT License

Copyright (c) Tailwind Labs, Inc.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
