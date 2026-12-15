// Tailwind CSS's default theme (v3.4), as its tailwind.config's defaults have it: the colour palette, the spacing
// scale, the font sizes, the radii, the shadows, the screens. `Tailwind.configure` extends or replaces any of them.
module Tailwind
{
    import { Map } from System.Collections;

    /** A theme: every scale a utility reads, by name. */
    public class Theme
    {
        /** Colours by name: "blue-500", "black", "brand" (`#rrggbb`, or any CSS colour). */
        public colors = new Map<string, string>();

        /** Spacing by step, in pixels, besides `n` steps of 4 px (`p-4` is 16 px): "px" is 1. */
        public spacing = new Map<string, double>();

        /** Font sizes by name, in pixels: "xs" 12 ... "9xl" 128. */
        public fontSizes = new Map<string, double>();

        /** The line height each font size brings, in pixels. */
        public lineHeights = new Map<string, double>();

        /** Font families by name: "sans", "serif", "mono". */
        public fontFamilies = new Map<string, string>();

        /** Font weights by name: "thin" 100 ... "black" 900. */
        public fontWeights = new Map<string, int>();

        /** Corner radii by name, in pixels: "" (`rounded`) 4, "lg" 8, "full" 9999. */
        public radii = new Map<string, double>();

        /** Shadows by name, as CSS box-shadow: "" (`shadow`), "sm", "md", "lg", "xl", "2xl", "inner", "none". */
        public shadows = new Map<string, string>();

        /** Blur radii by name, in pixels: "" (`blur`) 8, "sm" 4 ... "3xl" 64. */
        public blurs = new Map<string, double>();

        /** Screens (breakpoints) by name: the least window width, in pixels, at which `md:` and the rest apply. */
        public screens = new Map<string, double>();

        /** Maximum widths by name, in pixels (`max-w-md`). */
        public maxWidths = new Map<string, double>();

        /** Letter spacing by name, in em (`tracking-wide`). */
        public tracking = new Map<string, double>();

        /** Line heights by name, as a multiple of the font size (`leading-tight`). */
        public leading = new Map<string, double>();

        /** Tailwind's own theme. */
        public Theme()
        {
            self.colors.set("black", "#000000");
            self.colors.set("white", "#ffffff");
            self.colors.set("transparent", "transparent");
            self.colors.set("current", "currentColor");
            self.colors.set("inherit", "inherit");
            const shades = ["50", "100", "200", "300", "400", "500", "600", "700", "800", "900", "950"];
            foreach (const line in Theme.palette().split("\n"))
            {
                const row = line.trim();
                if (row.length == 0) { continue; }
                const colon = row.indexOf(":");
                const name = row.substring(0, colon);
                const hexes = row.substring(colon + 1).split(",");
                for (let i = 0; i < hexes.length; i++) { self.colors.set(name + "-" + shades[i], "#" + hexes[i]); }
            }

            self.spacing.set("px", 1.0);

            const sizes = ["xs", "sm", "base", "lg", "xl", "2xl", "3xl", "4xl", "5xl", "6xl", "7xl", "8xl", "9xl"];
            const px = [12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 30.0, 36.0, 48.0, 60.0, 72.0, 96.0, 128.0];
            const lines = [16.0, 20.0, 24.0, 28.0, 28.0, 32.0, 36.0, 40.0, 48.0, 60.0, 72.0, 96.0, 128.0];
            for (let i = 0; i < sizes.length; i++)
            {
                self.fontSizes.set(sizes[i], px[i]);
                self.lineHeights.set(sizes[i], lines[i]);
            }

            self.fontFamilies.set("sans", "sans-serif");
            self.fontFamilies.set("serif", "serif");
            self.fontFamilies.set("mono", "monospace");

            const weights = ["thin", "extralight", "light", "normal", "medium", "semibold", "bold", "extrabold", "black"];
            for (let i = 0; i < weights.length; i++) { self.fontWeights.set(weights[i], (i + 1) * 100); }

            const radiusNames = ["none", "sm", "", "md", "lg", "xl", "2xl", "3xl", "full"];
            const radiusPx = [0.0, 2.0, 4.0, 6.0, 8.0, 12.0, 16.0, 24.0, 9999.0];
            for (let i = 0; i < radiusNames.length; i++) { self.radii.set(radiusNames[i], radiusPx[i]); }

            self.shadows.set("sm", "0 1px 2px 0 rgba(0, 0, 0, 0.05)");
            self.shadows.set("", "0 1px 3px 0 rgba(0, 0, 0, 0.1), 0 1px 2px -1px rgba(0, 0, 0, 0.1)");
            self.shadows.set("md", "0 4px 6px -1px rgba(0, 0, 0, 0.1), 0 2px 4px -2px rgba(0, 0, 0, 0.1)");
            self.shadows.set("lg", "0 10px 15px -3px rgba(0, 0, 0, 0.1), 0 4px 6px -4px rgba(0, 0, 0, 0.1)");
            self.shadows.set("xl", "0 20px 25px -5px rgba(0, 0, 0, 0.1), 0 8px 10px -6px rgba(0, 0, 0, 0.1)");
            self.shadows.set("2xl", "0 25px 50px -12px rgba(0, 0, 0, 0.25)");
            self.shadows.set("inner", "inset 0 2px 4px 0 rgba(0, 0, 0, 0.05)");
            self.shadows.set("none", "none");

            const blurNames = ["none", "sm", "", "md", "lg", "xl", "2xl", "3xl"];
            const blurPx = [0.0, 4.0, 8.0, 12.0, 16.0, 24.0, 40.0, 64.0];
            for (let i = 0; i < blurNames.length; i++) { self.blurs.set(blurNames[i], blurPx[i]); }

            self.screens.set("sm", 640.0);
            self.screens.set("md", 768.0);
            self.screens.set("lg", 1024.0);
            self.screens.set("xl", 1280.0);
            self.screens.set("2xl", 1536.0);

            const widthNames = ["3xs", "2xs", "xs", "sm", "md", "lg", "xl", "2xl", "3xl", "4xl", "5xl", "6xl", "7xl", "prose"];
            const widthPx = [256.0, 288.0, 320.0, 384.0, 448.0, 512.0, 576.0, 672.0, 768.0, 896.0, 1024.0, 1152.0, 1280.0, 650.0];
            for (let i = 0; i < widthNames.length; i++) { self.maxWidths.set(widthNames[i], widthPx[i]); }

            self.tracking.set("tighter", -0.05);
            self.tracking.set("tight", -0.025);
            self.tracking.set("normal", 0.0);
            self.tracking.set("wide", 0.025);
            self.tracking.set("wider", 0.05);
            self.tracking.set("widest", 0.1);

            self.leading.set("none", 1.0);
            self.leading.set("tight", 1.25);
            self.leading.set("snug", 1.375);
            self.leading.set("normal", 1.5);
            self.leading.set("relaxed", 1.625);
            self.leading.set("loose", 2.0);
        }

        // Each colour's shades 50, 100, 200 ... 900, 950, in that order (in a function: a module's fields are set file
        // by file, and Tailwind's theme is made while they load)
        private static function palette(): string
        {
            return """
slate:f8fafc,f1f5f9,e2e8f0,cbd5e1,94a3b8,64748b,475569,334155,1e293b,0f172a,020617
gray:f9fafb,f3f4f6,e5e7eb,d1d5db,9ca3af,6b7280,4b5563,374151,1f2937,111827,030712
zinc:fafafa,f4f4f5,e4e4e7,d4d4d8,a1a1aa,71717a,52525b,3f3f46,27272a,18181b,09090b
neutral:fafafa,f5f5f5,e5e5e5,d4d4d4,a3a3a3,737373,525252,404040,262626,171717,0a0a0a
stone:fafaf9,f5f5f4,e7e5e4,d6d3d1,a8a29e,78716c,57534e,44403c,292524,1c1917,0c0a09
red:fef2f2,fee2e2,fecaca,fca5a5,f87171,ef4444,dc2626,b91c1c,991b1b,7f1d1d,450a0a
orange:fff7ed,ffedd5,fed7aa,fdba74,fb923c,f97316,ea580c,c2410c,9a3412,7c2d12,431407
amber:fffbeb,fef3c7,fde68a,fcd34d,fbbf24,f59e0b,d97706,b45309,92400e,78350f,451a03
yellow:fefce8,fef9c3,fef08a,fde047,facc15,eab308,ca8a04,a16207,854d0e,713f12,422006
lime:f7fee7,ecfccb,d9f99d,bef264,a3e635,84cc16,65a30d,4d7c0f,3f6212,365314,1a2e05
green:f0fdf4,dcfce7,bbf7d0,86efac,4ade80,22c55e,16a34a,15803d,166534,14532d,052e16
emerald:ecfdf5,d1fae5,a7f3d0,6ee7b7,34d399,10b981,059669,047857,065f46,064e3b,022c22
teal:f0fdfa,ccfbf1,99f6e4,5eead4,2dd4bf,14b8a6,0d9488,0f766e,115e59,134e4a,042f2e
cyan:ecfeff,cffafe,a5f3fc,67e8f9,22d3ee,06b6d4,0891b2,0e7490,155e75,164e63,083344
sky:f0f9ff,e0f2fe,bae6fd,7dd3fc,38bdf8,0ea5e9,0284c7,0369a1,075985,0c4a6e,082f49
blue:eff6ff,dbeafe,bfdbfe,93c5fd,60a5fa,3b82f6,2563eb,1d4ed8,1e40af,1e3a8a,172554
indigo:eef2ff,e0e7ff,c7d2fe,a5b4fc,818cf8,6366f1,4f46e5,4338ca,3730a3,312e81,1e1b4b
violet:f5f3ff,ede9fe,ddd6fe,c4b5fd,a78bfa,8b5cf6,7c3aed,6d28d9,5b21b6,4c1d95,2e1065
purple:faf5ff,f3e8ff,e9d5ff,d8b4fe,c084fc,a855f7,9333ea,7e22ce,6b21a8,581c87,3b0764
fuchsia:fdf4ff,fae8ff,f5d0fe,f0abfc,e879f9,d946ef,c026d3,a21caf,86198f,701a75,4a044e
pink:fdf2f8,fce7f3,fbcfe8,f9a8d4,f472b6,ec4899,db2777,be185d,9d174d,831843,500724
rose:fff1f2,ffe4e6,fecdd3,fda4af,fb7185,f43f5e,e11d48,be123c,9f1239,881337,4c0519
""";

        }
    }
}
