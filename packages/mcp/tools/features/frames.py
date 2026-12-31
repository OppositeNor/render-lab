"""Offscreen page, demonstration, timeline and PNG comparison tools."""

from pathlib import Path

from . import Context, Object, Registry, images, utils
from .snapshot import PAGE, PREVIEW, STRING, check_names


def register(registry: Registry) -> None:
    source = {"oneOf": [utils.parameters(["page"], **PAGE), {**STRING, "description": "Local PNG path"}]}
    frames = {"type": "array", "minItems": 1, "items": {"type": "integer", "minimum": 0}}
    size = {**STRING, "description": "WIDTHxHEIGHT or a render preset such as 720p"}

    registry.add("demo", "Render viewer:<demo> for an installed investigation.",
                 utils.parameters(["package", "demo"], package=STRING, demo=STRING, max_side=PREVIEW), demo, gpu=True)
    registry.add("timeline_frames", "Render zero-based frames from a local timeline JSON in request order.",
                 utils.parameters(["package", "timeline", "frames"], package=STRING, timeline=STRING,
                                  frames=frames, size=size, max_side=PREVIEW), timeline_frames, gpu=True)
    registry.add("compare", "Return A, B and their absolute pixel difference. Compare full-size RGBA "
                 "pixels from snapshots or local PNGs of equal dimensions and up to 8 bits per channel.",
                 utils.parameters(["a", "b"], a=source, b=source, max_side=PREVIEW), compare, gpu=True)


def demo(ctx: Context, args: Object) -> Object:
    check_names(args)
    path = ctx.snapshot("viewer:" + args["demo"], args["package"])
    return images([path], {}, max_side=args.get("max_side"))


def timeline_frames(ctx: Context, args: Object) -> Object:
    check_names(args)
    directory = ctx.directory
    frames = args["frames"]
    command = ["render", "--timeline", args["timeline"]]
    if "size" in args:
        command.extend(["--resolution", args["size"]])
    # The renderer reports the GPU and progress on stderr even when every frame succeeds.
    child = utils.run_cli(*command, "--snapshot", ",".join(map(str, frames)), "--snapshot-dir", str(directory),
                          package=args["package"], timeout=180, env=ctx.env)
    if child.returncode:
        detail = child.stderr[-4096:].decode("utf-8", "replace").strip()
        raise RuntimeError(f"Render Lab exited with {child.returncode}: {detail}")
    paths = [directory / f"frame-{frame:06d}.png" for frame in frames]
    for frame, path in zip(frames, paths):
        if not path.is_file():
            raise ValueError(f"Timeline did not produce frame {frame}")
    return images(paths, {"frames": frames}, max_side=args.get("max_side"))


def compare(ctx: Context, args: Object) -> Object:
    check_names(args)
    try:
        from PIL import Image, ImageChops
    except ImportError as exc:
        raise ValueError("compare requires Pillow in the Render Lab Python environment") from exc

    directory = ctx.directory
    inputs = []
    paths = []
    for key in ("a", "b"):
        source = args[key]
        original = ctx.snapshot(**source) if isinstance(source, dict) else Path(source)
        if not original.is_file():
            raise ValueError(f"Expected a PNG file at {original}")
        try:
            with original.open("rb") as stream:
                # Read the IHDR bit depth before Pillow reduces 16-bit colour channels to 8 bits.
                header = stream.read(25)
                if header[12:16] == b"IHDR" and header[24:25] == b"\x10":
                    raise ValueError("16-bit PNGs are unsupported. Use up to 8 bits per channel.")
                stream.seek(0)
                with Image.open(stream, formats=["PNG"]) as image:
                    depth = header[24]
                    if image.mode in ("1", "L") and depth in (1, 2, 4):
                        # Pillow expands grayscale samples to 8 bits but can leave tRNS at the source depth.
                        sample = image.info.get("transparency")
                        maximum = (1 << depth) - 1
                        if isinstance(sample, int) and 0 <= sample <= maximum:
                            image.info["transparency"] = sample * 255 // maximum
                    pixels = image.convert("RGBA")
        except (Image.DecompressionBombError, IndexError, OSError, SyntaxError, ValueError) as exc:
            raise ValueError(f"Cannot decode {original}: {exc}") from exc
        if isinstance(source, str):
            original = directory / f"{key}.png"
            pixels.save(original)
        inputs.append(pixels)
        paths.append(original)
    if inputs[0].size != inputs[1].size:
        raise ValueError(f"Image sizes differ: {inputs[0].size} and {inputs[1].size}")
    red, green, blue, alpha = ImageChops.difference(*inputs).split()
    # Count each pixel once and show a change in opacity in all three colour channels.
    channels = [ImageChops.lighter(channel, alpha) for channel in (red, green, blue)]
    mask = ImageChops.lighter(ImageChops.lighter(*channels[:2]), channels[2])
    count = sum(mask.histogram()[1:])
    diff = directory / "diff.png"
    Image.merge("RGB", channels).save(diff)
    return images([*paths, diff], {"different_pixels": count}, max_side=args.get("max_side"))
