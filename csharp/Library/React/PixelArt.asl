module React.PixelArt
{
    import { Tag } from React;
    import { Image, ImageProps } from React.Native;

    /** An Image drawn with nearest-neighbour sampling. Use it for pixel art at any scale. */
    public function PixelatedImage({ ...props }: ImageProps): Tag
    {
        return Image(props).prop("pixelated", true);
    }
}
